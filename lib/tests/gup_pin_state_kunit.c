// SPDX-License-Identifier: GPL-2.0
/*
 * KUnit tests for direct native GUP pin state entries.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/err.h>
#include <linux/errno.h>
#include <linux/gup-pin-state-rust.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mm_inline.h>
#include <linux/sched.h>

#define GP_WORKERS 4
#define GP_ITERATIONS 16
#define GP_WORK_TIMEOUT (10 * HZ)

enum gp_stage {
	GP_ENTRY = RUST_GUP_PIN_STATE_STAGE_ENTRY,
	GP_ACQUIRED = RUST_GUP_PIN_STATE_STAGE_ACQUIRED,
	GP_ROLLBACK = RUST_GUP_PIN_STATE_STAGE_ROLLBACK,
	GP_COMPLETE = RUST_GUP_PIN_STATE_STAGE_COMPLETE,
};

enum gp_entry {
	GP_UNPIN_PAGE = RUST_GUP_PIN_STATE_ENTRY_UNPIN_PAGE,
	GP_UNPIN_DIRTY = RUST_GUP_PIN_STATE_ENTRY_UNPIN_DIRTY,
	GP_UNPIN_RANGE_DIRTY = RUST_GUP_PIN_STATE_ENTRY_UNPIN_RANGE_DIRTY,
	GP_UNPIN_PAGES = RUST_GUP_PIN_STATE_ENTRY_UNPIN_PAGES,
	GP_UNPIN_FOLIO = RUST_GUP_PIN_STATE_ENTRY_UNPIN_FOLIO,
	GP_GET_REMOTE = RUST_GUP_PIN_STATE_ENTRY_GET_REMOTE,
	GP_GET = RUST_GUP_PIN_STATE_ENTRY_GET,
	GP_GET_UNLOCKED = RUST_GUP_PIN_STATE_ENTRY_GET_UNLOCKED,
	GP_GET_FAST_ONLY = RUST_GUP_PIN_STATE_ENTRY_GET_FAST_ONLY,
	GP_GET_FAST = RUST_GUP_PIN_STATE_ENTRY_GET_FAST,
	GP_PIN_FAST = RUST_GUP_PIN_STATE_ENTRY_PIN_FAST,
	GP_PIN_REMOTE = RUST_GUP_PIN_STATE_ENTRY_PIN_REMOTE,
	GP_PIN = RUST_GUP_PIN_STATE_ENTRY_PIN,
	GP_PIN_UNLOCKED = RUST_GUP_PIN_STATE_ENTRY_PIN_UNLOCKED,
};

struct gp_retry_mark {
	u32 entry;
	u32 complete;
	u32 failures;
};

struct gp_worker {
	struct mm_struct *mm;
	unsigned long addr;
	unsigned int error;
	struct completion done;
};

static u32 gp_count(u32 entry, u32 stage)
{
	return rust_gup_pin_state_test_count(entry, stage);
}

static struct gp_retry_mark gp_retry_begin(u32 entry)
{
	struct gp_retry_mark mark = {
		.entry = gp_count(entry, GP_ENTRY),
		.complete = gp_count(entry, GP_COMPLETE),
		.failures = rust_gup_pin_state_test_failures(),
	};

	rust_gup_pin_state_test_fail_next(entry);
	return mark;
}

static void gp_retry_expect_failed(struct kunit *test, u32 entry,
				   const struct gp_retry_mark *mark, long ret)
{
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, mark->entry + 1, gp_count(entry, GP_ENTRY));
	KUNIT_EXPECT_EQ(test, mark->complete, gp_count(entry, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, mark->failures + 1,
			rust_gup_pin_state_test_failures());
}

static void gp_retry_expect_completed(struct kunit *test, u32 entry,
				      const struct gp_retry_mark *mark)
{
	KUNIT_EXPECT_EQ(test, mark->entry + 2, gp_count(entry, GP_ENTRY));
	KUNIT_EXPECT_EQ(test, mark->complete + 1, gp_count(entry, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, mark->failures + 1,
			rust_gup_pin_state_test_failures());
}

static unsigned long gp_map_fixed(struct kunit *test, unsigned long start,
				  unsigned long size)
{
	unsigned long flags, mapped, prot;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	prot = PROT_READ | PROT_WRITE;
	flags = MAP_FIXED_NOREPLACE | MAP_PRIVATE | MAP_ANONYMOUS;
	mapped = kunit_vm_mmap(test, NULL, start, size, prot, flags, 0);
	KUNIT_ASSERT_EQ(test, start, mapped);
	return mapped;
}

static void gp_put_pages(struct page **pages, unsigned long amount)
{
	unsigned long index;

	for (index = 0; index < amount; index++)
		put_page(pages[index]);
}

static void gp_prefault_pin(struct kunit *test, unsigned long base,
			    unsigned long amount, struct page **pages)
{
	long ret;

	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_ASSERT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);
}

static int gp_folio_ref(struct page *page)
{
	return folio_ref_count(page_folio(page));
}

static void gp_validation(struct kunit *test)
{
	static const unsigned long base = 0x60000000UL;
	static const unsigned long missing = 0x60200000UL;
	struct page *pages[2];
	unsigned int flags;
	long ret;

	gp_map_fixed(test, base, 2 * PAGE_SIZE);
	rust_gup_pin_state_test_reset();

	flags = FOLL_WRITE | FOLL_LONGTERM;
	kunit_warning_suppress(test)
	{
		ret = get_user_pages_fast_only(base, 1, flags, pages);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}

	KUNIT_EXPECT_EQ(test, 0,
			get_user_pages_fast(base, 0, FOLL_WRITE, pages));
	KUNIT_EXPECT_EQ(test, -EOVERFLOW,
			get_user_pages_fast(ULONG_MAX & PAGE_MASK, 2,
					    FOLL_WRITE, pages));
	KUNIT_EXPECT_EQ(test, -EFAULT,
			get_user_pages_fast(missing, 1, FOLL_WRITE, pages));
	KUNIT_EXPECT_EQ(test, 3, gp_count(GP_GET_FAST, GP_ENTRY));
	KUNIT_EXPECT_EQ(test, 3, gp_count(GP_GET_FAST, GP_COMPLETE));
}

static void gp_slow_entries(struct kunit *test)
{
	static const unsigned long base = 0x60400000UL;
	const unsigned long amount = 3;
	struct page *pages[4];
	struct gp_retry_mark mark;
	struct mm_struct *mm;
	int locked;
	long ret;

	gp_map_fixed(test, base, amount * PAGE_SIZE);
	mm = current->mm;
	rust_gup_pin_state_test_reset();

	mmap_read_lock(mm);
	ret = get_user_pages(base, amount, FOLL_WRITE, pages);
	mmap_read_unlock(mm);
	KUNIT_EXPECT_EQ(test, amount, ret);
	gp_put_pages(pages, amount);

	mmap_read_lock(mm);
	ret = pin_user_pages(base, amount, FOLL_WRITE, pages);
	mmap_read_unlock(mm);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);

	ret = get_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	gp_put_pages(pages, amount);

	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);

	mmap_read_lock(mm);
	locked = 1;
	ret = get_user_pages_remote(mm, base, amount, FOLL_WRITE, pages,
				    &locked);
	KUNIT_EXPECT_EQ(test, 1, locked);
	mmap_read_unlock(mm);
	KUNIT_EXPECT_EQ(test, amount, ret);
	gp_put_pages(pages, amount);

	mmap_read_lock(mm);
	locked = 1;
	ret = pin_user_pages_remote(mm, base, amount, FOLL_WRITE, pages,
				    &locked);
	KUNIT_EXPECT_EQ(test, 1, locked);
	mmap_read_unlock(mm);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);

	ret = pin_user_pages_unlocked(base, amount + 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);

	mark = gp_retry_begin(GP_PIN_UNLOCKED);
	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	gp_retry_expect_failed(test, GP_PIN_UNLOCKED, &mark, ret);
	KUNIT_EXPECT_TRUE(test, IS_ERR_VALUE((unsigned long)ret));
	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);
	gp_retry_expect_completed(test, GP_PIN_UNLOCKED, &mark);

	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_GET_REMOTE, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_GET, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_GET_UNLOCKED, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_PIN_REMOTE, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_PIN, GP_COMPLETE));
}

static void gp_fast_entries(struct kunit *test)
{
	static const unsigned long base = 0x60800000UL;
	static const unsigned long missing = 0x60a00000UL;
	const unsigned long amount = 3;
	struct page *pages[4];
	struct gp_retry_mark mark;
	long ret;

	gp_map_fixed(test, base, amount * PAGE_SIZE);
	gp_prefault_pin(test, base, amount, pages);
	rust_gup_pin_state_test_reset();

	ret = get_user_pages_fast_only(base, amount, FOLL_WRITE, pages);
	KUNIT_EXPECT_EQ(test, IS_ENABLED(CONFIG_HAVE_GUP_FAST) ? amount : 0,
			ret);
	if (ret > 0)
		gp_put_pages(pages, ret);

	ret = get_user_pages_fast(base, amount, FOLL_WRITE, pages);
	KUNIT_EXPECT_EQ(test, amount, ret);
	gp_put_pages(pages, amount);

	ret = pin_user_pages_fast(base, amount, FOLL_WRITE, pages);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);

	KUNIT_EXPECT_EQ(test, 0,
			get_user_pages_fast_only(missing, 1, FOLL_WRITE,
						 pages));

	mark = gp_retry_begin(GP_PIN_FAST);
	ret = pin_user_pages_fast(base, amount, FOLL_WRITE, pages);
	gp_retry_expect_failed(test, GP_PIN_FAST, &mark, ret);
	ret = pin_user_pages_fast(base, amount, FOLL_WRITE, pages);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);
	gp_retry_expect_completed(test, GP_PIN_FAST, &mark);

	KUNIT_EXPECT_EQ(test, 2, gp_count(GP_GET_FAST_ONLY, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_GET_FAST, GP_COMPLETE));
}

static void gp_partial_acquisition(struct kunit *test)
{
	static const unsigned long base = 0x60c00000UL;
	const unsigned long amount = 3;
	struct page *pages[5];
	long ret;

	gp_map_fixed(test, base, amount * PAGE_SIZE);
	rust_gup_pin_state_test_reset();

	ret = pin_user_pages_unlocked(base, amount + 2, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);

	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages(pages, amount);

	KUNIT_EXPECT_EQ(test, 2, gp_count(GP_PIN_UNLOCKED, GP_ENTRY));
	KUNIT_EXPECT_EQ(test, 2, gp_count(GP_PIN_UNLOCKED, GP_ACQUIRED));
	KUNIT_EXPECT_EQ(test, 2, gp_count(GP_PIN_UNLOCKED, GP_COMPLETE));
}

static void gp_release_entries(struct kunit *test)
{
	static const unsigned long base = 0x61000000UL;
	const unsigned long amount = 3;
	struct page *pages[4];
	struct page *page;
	int baseline;
	long ret;

	gp_map_fixed(test, base, amount * PAGE_SIZE);
	gp_prefault_pin(test, base, amount, pages);
	baseline = gp_folio_ref(pages[0]);
	rust_gup_pin_state_test_reset();

	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_page(pages[0]);
	unpin_user_pages(&pages[1], amount - 1);

	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages_dirty_lock(pages, amount, true);

	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_pages_dirty_lock(pages, amount, false);

	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, amount, ret);
	unpin_user_folio(page_folio(pages[0]), 1);
	unpin_user_pages(&pages[1], amount - 1);

	ret = pin_user_pages_unlocked(base, 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, 1, ret);
	page = pages[0];
	unpin_user_page_range_dirty_lock(page, 1, true);

	KUNIT_EXPECT_EQ(test, baseline, gp_folio_ref(page));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_UNPIN_PAGE, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_UNPIN_RANGE_DIRTY, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_UNPIN_FOLIO, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2, gp_count(GP_UNPIN_DIRTY, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2, gp_count(GP_UNPIN_PAGES, GP_COMPLETE));
}

static void gp_entry_failures(struct kunit *test)
{
	static const unsigned long base = 0x61200000UL;
	struct gp_retry_mark mark;
	struct page *pages[2];
	struct page *page;
	struct mm_struct *mm;
	int baseline;
	int elevated;
	int locked;
	long ret;

	gp_map_fixed(test, base, 2 * PAGE_SIZE);
	gp_prefault_pin(test, base, 2, pages);
	baseline = gp_folio_ref(pages[0]);
	mm = current->mm;

	rust_gup_pin_state_test_reset();
	mmap_read_lock(mm);
	locked = 1;
	mark = gp_retry_begin(GP_GET_REMOTE);
	ret = get_user_pages_remote(mm, base, 2, FOLL_WRITE, pages, &locked);
	mmap_read_unlock(mm);
	gp_retry_expect_failed(test, GP_GET_REMOTE, &mark, ret);
	KUNIT_EXPECT_EQ(test, 1, locked);

	rust_gup_pin_state_test_reset();
	mmap_read_lock(mm);
	mark = gp_retry_begin(GP_GET);
	ret = get_user_pages(base, 2, FOLL_WRITE, pages);
	mmap_read_unlock(mm);
	gp_retry_expect_failed(test, GP_GET, &mark, ret);

	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_GET_UNLOCKED);
	ret = get_user_pages_unlocked(base, 2, pages, FOLL_WRITE);
	gp_retry_expect_failed(test, GP_GET_UNLOCKED, &mark, ret);

	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_GET_FAST_ONLY);
	ret = get_user_pages_fast_only(base, 2, FOLL_WRITE, pages);
	gp_retry_expect_failed(test, GP_GET_FAST_ONLY, &mark, ret);

	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_GET_FAST);
	ret = get_user_pages_fast(base, 2, FOLL_WRITE, pages);
	gp_retry_expect_failed(test, GP_GET_FAST, &mark, ret);

	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_PIN_FAST);
	ret = pin_user_pages_fast(base, 2, FOLL_WRITE, pages);
	gp_retry_expect_failed(test, GP_PIN_FAST, &mark, ret);

	rust_gup_pin_state_test_reset();
	mmap_read_lock(mm);
	locked = 1;
	mark = gp_retry_begin(GP_PIN_REMOTE);
	ret = pin_user_pages_remote(mm, base, 2, FOLL_WRITE, pages, &locked);
	mmap_read_unlock(mm);
	gp_retry_expect_failed(test, GP_PIN_REMOTE, &mark, ret);
	KUNIT_EXPECT_EQ(test, 1, locked);

	rust_gup_pin_state_test_reset();
	mmap_read_lock(mm);
	mark = gp_retry_begin(GP_PIN);
	ret = pin_user_pages(base, 2, FOLL_WRITE, pages);
	mmap_read_unlock(mm);
	gp_retry_expect_failed(test, GP_PIN, &mark, ret);

	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_PIN_UNLOCKED);
	ret = pin_user_pages_unlocked(base, 2, pages, FOLL_WRITE);
	gp_retry_expect_failed(test, GP_PIN_UNLOCKED, &mark, ret);

	ret = pin_user_pages_unlocked(base, 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, 1, ret);
	page = pages[0];
	elevated = gp_folio_ref(page);
	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_UNPIN_PAGE);
	unpin_user_page(page);
	KUNIT_EXPECT_EQ(test, elevated, gp_folio_ref(page));
	KUNIT_EXPECT_EQ(test, mark.entry + 1,
			gp_count(GP_UNPIN_PAGE, GP_ENTRY));
	KUNIT_EXPECT_EQ(test, mark.complete,
			gp_count(GP_UNPIN_PAGE, GP_COMPLETE));
	unpin_user_page(page);
	KUNIT_EXPECT_EQ(test, baseline, gp_folio_ref(page));
	KUNIT_EXPECT_EQ(test, mark.complete + 1,
			gp_count(GP_UNPIN_PAGE, GP_COMPLETE));

	ret = pin_user_pages_unlocked(base, 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, 1, ret);
	elevated = gp_folio_ref(pages[0]);
	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_UNPIN_PAGES);
	unpin_user_pages(pages, 1);
	KUNIT_EXPECT_EQ(test, elevated, gp_folio_ref(pages[0]));
	unpin_user_pages(pages, 1);
	KUNIT_EXPECT_EQ(test, baseline, gp_folio_ref(pages[0]));
	KUNIT_EXPECT_EQ(test, mark.complete + 1,
			gp_count(GP_UNPIN_PAGES, GP_COMPLETE));

	ret = pin_user_pages_unlocked(base, 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, 1, ret);
	elevated = gp_folio_ref(pages[0]);
	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_UNPIN_DIRTY);
	unpin_user_pages_dirty_lock(pages, 1, false);
	KUNIT_EXPECT_EQ(test, elevated, gp_folio_ref(pages[0]));
	unpin_user_pages_dirty_lock(pages, 1, false);
	KUNIT_EXPECT_EQ(test, baseline, gp_folio_ref(pages[0]));
	KUNIT_EXPECT_EQ(test, mark.complete + 1,
			gp_count(GP_UNPIN_DIRTY, GP_COMPLETE));

	ret = pin_user_pages_unlocked(base, 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, 1, ret);
	elevated = gp_folio_ref(pages[0]);
	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_UNPIN_RANGE_DIRTY);
	unpin_user_page_range_dirty_lock(pages[0], 1, false);
	KUNIT_EXPECT_EQ(test, elevated, gp_folio_ref(pages[0]));
	unpin_user_page_range_dirty_lock(pages[0], 1, false);
	KUNIT_EXPECT_EQ(test, baseline, gp_folio_ref(pages[0]));
	KUNIT_EXPECT_EQ(test, mark.complete + 1,
			gp_count(GP_UNPIN_RANGE_DIRTY, GP_COMPLETE));

	ret = pin_user_pages_unlocked(base, 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, 1, ret);
	elevated = gp_folio_ref(pages[0]);
	rust_gup_pin_state_test_reset();
	mark = gp_retry_begin(GP_UNPIN_FOLIO);
	unpin_user_folio(page_folio(pages[0]), 1);
	KUNIT_EXPECT_EQ(test, elevated, gp_folio_ref(pages[0]));
	unpin_user_folio(page_folio(pages[0]), 1);
	KUNIT_EXPECT_EQ(test, baseline, gp_folio_ref(pages[0]));
	KUNIT_EXPECT_EQ(test, mark.complete + 1,
			gp_count(GP_UNPIN_FOLIO, GP_COMPLETE));
}

static void gp_failure_recovery(struct kunit *test)
{
	static const unsigned long base = 0x61400000UL;
	const unsigned long amount = 3;
	struct page *pages[4];
	int before[3];
	int elevated;
	long ret;
	u32 index;

	gp_map_fixed(test, base, amount * PAGE_SIZE);
	gp_prefault_pin(test, base, amount, pages);
	for (index = 0; index < amount; index++)
		before[index] = gp_folio_ref(pages[index]);

	rust_gup_pin_state_test_reset();
	rust_gup_pin_state_test_fail_after(GP_PIN_UNLOCKED, 1);
	ret = pin_user_pages_unlocked(base, amount, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_PIN_UNLOCKED, GP_ACQUIRED));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_PIN_UNLOCKED, GP_ROLLBACK));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_PIN_UNLOCKED, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, rust_gup_pin_state_test_failures());
	for (index = 0; index < amount; index++)
		KUNIT_EXPECT_EQ(test, before[index],
				gp_folio_ref(pages[index]));

	rust_gup_pin_state_test_reset();
	rust_gup_pin_state_test_fail_after(GP_GET_FAST_ONLY, 1);
	ret = get_user_pages_fast_only(base, amount, FOLL_WRITE, pages);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_GET_FAST_ONLY, GP_ACQUIRED));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_GET_FAST_ONLY, GP_ROLLBACK));
	KUNIT_EXPECT_EQ(test, 1, rust_gup_pin_state_test_failures());
	for (index = 0; index < amount; index++)
		KUNIT_EXPECT_EQ(test, before[index],
				gp_folio_ref(pages[index]));

	ret = pin_user_pages_unlocked(base, 1, pages, FOLL_WRITE);
	KUNIT_EXPECT_EQ(test, 1, ret);
	elevated = gp_folio_ref(pages[0]);
	rust_gup_pin_state_test_reset();
	rust_gup_pin_state_test_fail_next(GP_UNPIN_PAGE);
	unpin_user_page(pages[0]);
	KUNIT_EXPECT_EQ(test, elevated, gp_folio_ref(pages[0]));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_UNPIN_PAGE, GP_ENTRY));
	KUNIT_EXPECT_EQ(test, 0, gp_count(GP_UNPIN_PAGE, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, rust_gup_pin_state_test_failures());
	unpin_user_page(pages[0]);
	KUNIT_EXPECT_EQ(test, before[0], gp_folio_ref(pages[0]));
	KUNIT_EXPECT_EQ(test, 1, gp_count(GP_UNPIN_PAGE, GP_COMPLETE));
}

static int gp_worker_fn(void *data)
{
	struct gp_worker *worker = data;
	unsigned int iteration;

	kthread_use_mm(worker->mm);
	for (iteration = 0; iteration < GP_ITERATIONS; iteration++) {
		struct page *page;
		long ret;

		ret = pin_user_pages_fast(worker->addr, 1, FOLL_WRITE, &page);
		if (ret != 1) {
			worker->error = -EIO;
			break;
		}
		unpin_user_page(page);

		ret = pin_user_pages_unlocked(worker->addr, 1, &page,
					      FOLL_WRITE);
		if (ret != 1) {
			worker->error = -EIO;
			break;
		}
		unpin_user_page(page);

		ret = get_user_pages_fast_only(worker->addr, 1, FOLL_WRITE,
					       &page);
		if (ret != 1) {
			worker->error = -EIO;
			break;
		}
		put_page(page);
		cond_resched();
	}
	kthread_unuse_mm(worker->mm);
	complete(&worker->done);
	return 0;
}

static void gp_concurrent(struct kunit *test)
{
	static const unsigned long base = 0x61800000UL;
	const unsigned long amount = GP_WORKERS * PAGE_SIZE;
	struct gp_worker workers[GP_WORKERS];
	struct task_struct *tasks[GP_WORKERS];
	struct page *pages[GP_WORKERS];
	unsigned long timeout;
	unsigned int index;

	gp_map_fixed(test, base, amount);
	for (index = 0; index < GP_WORKERS; index++)
		gp_prefault_pin(test, base + index * PAGE_SIZE, 1,
				&pages[index]);

	rust_gup_pin_state_test_reset();
	for (index = 0; index < GP_WORKERS; index++) {
		workers[index].mm = current->mm;
		workers[index].addr = base + index * PAGE_SIZE;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(gp_worker_fn, &workers[index],
					   "gup-pin-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < GP_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      GP_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, GP_WORKERS * GP_ITERATIONS,
			gp_count(GP_PIN_FAST, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, GP_WORKERS * GP_ITERATIONS,
			gp_count(GP_PIN_UNLOCKED, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, GP_WORKERS * GP_ITERATIONS,
			gp_count(GP_GET_FAST_ONLY, GP_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2 * GP_WORKERS * GP_ITERATIONS,
			gp_count(GP_UNPIN_PAGE, GP_COMPLETE));
}

static struct kunit_case gp_test_cases[] = { KUNIT_CASE(gp_validation),
					     KUNIT_CASE(gp_slow_entries),
					     KUNIT_CASE(gp_fast_entries),
					     KUNIT_CASE(gp_partial_acquisition),
					     KUNIT_CASE(gp_release_entries),
					     KUNIT_CASE(gp_entry_failures),
					     KUNIT_CASE(gp_failure_recovery),
					     KUNIT_CASE(gp_concurrent),
					     {} };

static struct kunit_suite gp_test_suite = {
	.name = "gup-pin-state",
	.test_cases = gp_test_cases,
};

kunit_test_suite(gp_test_suite);
MODULE_DESCRIPTION("KUnit tests for direct native GUP pin state");
MODULE_LICENSE("GPL");
