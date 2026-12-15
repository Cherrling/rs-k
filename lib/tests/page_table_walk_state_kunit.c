// SPDX-License-Identifier: GPL-2.0
/*
 * KUnit tests for direct native page-table walk state entries.
 */

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/errno.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/hugetlb.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/page-table-walk-state-rust.h>
#include <linux/pagewalk.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>

#define PW_WORKERS 4
#define PW_ITERATIONS 16
#define PW_WORK_TIMEOUT (10 * HZ)

enum pw_stage {
	PW_ENTRY = RUST_PAGE_TABLE_WALK_STATE_STAGE_ENTRY,
	PW_COMPLETE = RUST_PAGE_TABLE_WALK_STATE_STAGE_COMPLETE,
};

enum pw_entry {
	PW_RANGE_UNSAFE = RUST_PAGE_TABLE_WALK_STATE_ENTRY_RANGE_UNSAFE,
	PW_RANGE = RUST_PAGE_TABLE_WALK_STATE_ENTRY_RANGE,
	PW_KERNEL = RUST_PAGE_TABLE_WALK_STATE_ENTRY_KERNEL,
	PW_KERNEL_LOCKLESS =
		RUST_PAGE_TABLE_WALK_STATE_ENTRY_KERNEL_LOCKLESS,
	PW_RANGE_DEBUG = RUST_PAGE_TABLE_WALK_STATE_ENTRY_RANGE_DEBUG,
	PW_VMA_RANGE_UNSAFE =
		RUST_PAGE_TABLE_WALK_STATE_ENTRY_VMA_RANGE_UNSAFE,
	PW_VMA_RANGE = RUST_PAGE_TABLE_WALK_STATE_ENTRY_VMA_RANGE,
	PW_VMA = RUST_PAGE_TABLE_WALK_STATE_ENTRY_VMA,
	PW_MAPPING = RUST_PAGE_TABLE_WALK_STATE_ENTRY_MAPPING,
};

struct pw_retry_mark {
	u32 entry;
	u32 complete;
	u32 failures;
};

struct pw_visit_state {
	unsigned int pgd;
	unsigned int p4d;
	unsigned int pud_entries;
	unsigned int pmd;
	unsigned int pte;
	unsigned int holes;
	unsigned int hugetlb;
	unsigned int test;
	unsigned int pre;
	unsigned int post;
	unsigned int install;
	int hole_depth[4];
	unsigned long hole_start[4];
	unsigned long hole_end[4];
	unsigned long pre_start[4];
	unsigned long pre_end[4];
	unsigned long hugetlb_start[4];
	unsigned long hugetlb_end[4];
	int test_ret;
	int pre_ret;
	int pte_ret;
	unsigned int pte_ret_at;
	int hole_ret;
	int hugetlb_ret;
	int install_ret;
	unsigned int install_ret_at;
	unsigned int pmd_again_once;
	unsigned int pmd_continue;
	unsigned int pud_again_once;
	unsigned int pud_continue;
};

struct pw_worker {
	struct mm_struct *mm;
	unsigned long start;
	unsigned long end;
	struct completion done;
	int error;
};

static int pw_kernel_anchor;

static u32 pw_count(u32 entry, u32 stage)
{
	return rust_page_table_walk_state_test_count(entry, stage);
}

static struct pw_retry_mark pw_retry_begin(u32 entry)
{
	struct pw_retry_mark mark = {
		.entry = pw_count(entry, PW_ENTRY),
		.complete = pw_count(entry, PW_COMPLETE),
		.failures = rust_page_table_walk_state_test_failures(),
	};

	rust_page_table_walk_state_test_fail_next(entry);
	return mark;
}

static void pw_retry_expect_failed(struct kunit *test, u32 entry,
				   const struct pw_retry_mark *mark,
				   int ret)
{
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, mark->entry + 1,
			pw_count(entry, PW_ENTRY));
	KUNIT_EXPECT_EQ(test, mark->complete,
			pw_count(entry, PW_COMPLETE));
	KUNIT_EXPECT_EQ(test, mark->failures + 1,
			rust_page_table_walk_state_test_failures());
}

static void pw_retry_expect_completed(struct kunit *test, u32 entry,
				      const struct pw_retry_mark *mark)
{
	KUNIT_EXPECT_EQ(test, mark->entry + 2,
			pw_count(entry, PW_ENTRY));
	KUNIT_EXPECT_EQ(test, mark->complete + 1,
			pw_count(entry, PW_COMPLETE));
	KUNIT_EXPECT_EQ(test, mark->failures + 1,
			rust_page_table_walk_state_test_failures());
}

static unsigned long pw_map_fixed(struct kunit *test, struct file *file,
				  unsigned long address, unsigned long length,
				  unsigned long prot, unsigned long flags,
				  unsigned long offset)
{
	unsigned long mapped;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mapped = kunit_vm_mmap(test, file, address, length, prot,
			       flags | MAP_FIXED_NOREPLACE, offset);
	KUNIT_ASSERT_EQ(test, address, mapped);
	return mapped;
}

static unsigned long pw_map(struct kunit *test, struct file *file,
			    unsigned long length, unsigned long prot,
			    unsigned long flags, unsigned long offset)
{
	unsigned long mapped;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mapped = kunit_vm_mmap(test, file, 0, length, prot, flags, offset);
	KUNIT_ASSERT_TRUE(test, mapped && !IS_ERR_VALUE(mapped));
	return mapped;
}

static struct vm_area_struct *pw_lookup_vma(struct kunit *test,
					    struct mm_struct *mm,
					    unsigned long start,
					    unsigned long end)
{
	struct vm_area_struct *vma;

	vma = find_vma(mm, start);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	KUNIT_ASSERT_EQ(test, start, vma->vm_start);
	KUNIT_ASSERT_EQ(test, end, vma->vm_end);
	return vma;
}

static void pw_file_put(void *data)
{
	fput(data);
}

static int pw_test_walk(unsigned long addr, unsigned long next,
			struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;

	state->test++;
	return state->test_ret;
}

static int pw_pre_vma(unsigned long start, unsigned long end,
		      struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;
	unsigned int index = state->pre;

	if (index < ARRAY_SIZE(state->pre_start)) {
		state->pre_start[index] = start;
		state->pre_end[index] = end;
	}
	state->pre++;
	return state->pre_ret;
}

static void pw_post_vma(struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;

	state->post++;
}

static int pw_pgd_entry(pgd_t *pgd, unsigned long addr, unsigned long next,
			struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;

	state->pgd++;
	return 0;
}

static int pw_pud_entry(pud_t *pud, unsigned long addr, unsigned long next,
			struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;

	state->pud_entries++;
	if (state->pud_again_once && state->pud_entries == 1)
		walk->action = ACTION_AGAIN;
	if (state->pud_continue)
		walk->action = ACTION_CONTINUE;
	return 0;
}

static int pw_pmd_entry(pmd_t *pmd, unsigned long addr, unsigned long next,
			struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;

	state->pmd++;
	if (state->pmd_again_once && state->pmd == 1)
		walk->action = ACTION_AGAIN;
	if (state->pmd_continue)
		walk->action = ACTION_CONTINUE;
	return 0;
}

static int pw_pte_entry(pte_t *pte, unsigned long addr, unsigned long next,
			struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;
	unsigned int count = ++state->pte;

	if (state->pte_ret && count == state->pte_ret_at)
		return state->pte_ret;
	return 0;
}

static int pw_pte_hole(unsigned long addr, unsigned long next, int depth,
		       struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;
	unsigned int index = state->holes;

	if (index < ARRAY_SIZE(state->hole_depth)) {
		state->hole_depth[index] = depth;
		state->hole_start[index] = addr;
		state->hole_end[index] = next;
	}
	state->holes++;
	return state->hole_ret;
}

static int pw_install_pte(unsigned long addr, unsigned long next,
			  pte_t *new_pte, struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;
	unsigned int count = ++state->install;

	if (state->install_ret && count == state->install_ret_at)
		return state->install_ret;
	*new_pte = pte_mkspecial(pfn_pte(page_to_pfn(ZERO_PAGE(addr)),
					 walk->vma->vm_page_prot));
	return 0;
}

#ifdef CONFIG_HUGETLB_PAGE
static int pw_hugetlb_entry(pte_t *pte, unsigned long hmask,
			    unsigned long addr, unsigned long next,
			    struct mm_walk *walk)
{
	struct pw_visit_state *state = walk->private;
	unsigned int index = state->hugetlb;

	if (index < ARRAY_SIZE(state->hugetlb_start)) {
		state->hugetlb_start[index] = addr;
		state->hugetlb_end[index] = next;
	}
	state->hugetlb++;
	return state->hugetlb_ret;
}
#endif

static int pw_real_depth(int depth)
{
	if (depth == 3 && PTRS_PER_PMD == 1)
		depth = 2;
	if (depth == 2 && PTRS_PER_PUD == 1)
		depth = 1;
	if (depth == 1 && PTRS_PER_P4D == 1)
		depth = 0;
	return depth;
}

static bool pw_pte_matches(struct mm_struct *mm, unsigned long addr,
			   pte_t expected)
{
	p4d_t *p4d;
	pud_t *pud;
	pmd_t *pmd;
	pte_t *pte;
	/* protects the mapped PTE page while the entry is checked */
	spinlock_t *ptl;
	bool matches;

	p4d = p4d_offset(pgd_offset(mm, addr), addr);
	if (p4d_none_or_clear_bad(p4d))
		return false;
	pud = pud_offset(p4d, addr);
	if (pud_none(*pud))
		return false;
	pmd = pmd_offset(pud, addr);
	if (pmd_none(*pmd) || pmd_leaf(*pmd))
		return false;
	pte = pte_offset_map_lock(mm, pmd, addr, &ptl);
	if (!pte)
		return false;
	matches = pte_val(ptep_get(pte)) == pte_val(expected);
	pte_unmap_unlock(pte, ptl);
	return matches;
}

static void pw_range_entries(struct kunit *test)
{
	static const unsigned long base = 0x40000000UL;
	const unsigned long end = base + 2 * PAGE_SIZE;
	struct pw_visit_state state;
	struct pw_retry_mark mark;
	struct mm_walk_ops ops = {
		.pte_entry = pw_pte_entry,
		.pte_hole = pw_pte_hole,
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_walk_ops install_ops = {
		.install_pte = pw_install_pte,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_struct *mm;
	int ret;

	pw_map_fixed(test, NULL, base, end - base,
		     PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, 0);
	mm = current->mm;
	rust_page_table_walk_state_test_reset();
	mmap_read_lock(mm);

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_RANGE_UNSAFE);
	ret = walk_page_range_mm_unsafe(mm, base, end, &ops, &state);
	pw_retry_expect_failed(test, PW_RANGE_UNSAFE, &mark, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);
	ret = walk_page_range_mm_unsafe(mm, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.post);
	KUNIT_EXPECT_GT(test, state.holes, 0U);
	pw_retry_expect_completed(test, PW_RANGE_UNSAFE, &mark);

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_RANGE);
	ret = walk_page_range(mm, base, end, &ops, &state);
	pw_retry_expect_failed(test, PW_RANGE, &mark, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);
	ret = walk_page_range(mm, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.post);
	KUNIT_EXPECT_GT(test, state.holes, 0U);
	pw_retry_expect_completed(test, PW_RANGE, &mark);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range(mm, base, base, &ops, &state));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range(NULL, base, end, &ops, &state));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range(mm, base, end, &install_ops, &state));

	mmap_read_unlock(mm);
}

static void pw_vma_entries(struct kunit *test)
{
	static const unsigned long base = 0x40200000UL;
	const unsigned long end = base + 2 * PAGE_SIZE;
	struct pw_visit_state state;
	struct pw_retry_mark mark;
	struct vm_area_struct *vma;
	struct mm_walk_ops ops = {
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_walk_ops install_ops = {
		.install_pte = pw_install_pte,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_struct *mm;
	int ret;

	pw_map_fixed(test, NULL, base, end - base,
		     PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, 0);
	mm = current->mm;
	rust_page_table_walk_state_test_reset();
	mmap_read_lock(mm);
	vma = pw_lookup_vma(test, mm, base, end);
	if (!vma) {
		mmap_read_unlock(mm);
		return;
	}

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_VMA_RANGE_UNSAFE);
	ret = walk_page_range_vma_unsafe(vma, base, end, &ops, &state);
	pw_retry_expect_failed(test, PW_VMA_RANGE_UNSAFE, &mark, ret);
	ret = walk_page_range_vma_unsafe(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.post);
	pw_retry_expect_completed(test, PW_VMA_RANGE_UNSAFE, &mark);

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_VMA_RANGE);
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	pw_retry_expect_failed(test, PW_VMA_RANGE, &mark, ret);
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.post);
	pw_retry_expect_completed(test, PW_VMA_RANGE, &mark);

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_VMA);
	ret = walk_page_vma(vma, &ops, &state);
	pw_retry_expect_failed(test, PW_VMA, &mark, ret);
	ret = walk_page_vma(vma, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.post);
	pw_retry_expect_completed(test, PW_VMA, &mark);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range_vma(vma, base, base, &ops, &state));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range_vma(vma, base, end + PAGE_SIZE,
					    &ops, &state));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range_vma(vma, base, end,
					    &install_ops, &state));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_vma(vma, &install_ops, &state));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_vma(NULL, &ops, &state));

	mmap_read_unlock(mm);
}

static void pw_kernel_entries(struct kunit *test)
{
	unsigned long anchor = (unsigned long)&pw_kernel_anchor;
	unsigned long start = anchor & PAGE_MASK;
	unsigned long end = start + PAGE_SIZE;
	struct pw_visit_state state;
	struct pw_retry_mark mark;
	struct mm_walk_ops ops = {
		.pgd_entry = pw_pgd_entry,
		.pte_hole = pw_pte_hole,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_walk_ops debug_ops = {
		.pte_entry = pw_pte_entry,
		.pte_hole = pw_pte_hole,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_walk_ops debug_install_ops = {
		.install_pte = pw_install_pte,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_struct *mm;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	rust_page_table_walk_state_test_reset();

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_KERNEL);
	ret = walk_kernel_page_table_range(start, end, &ops, NULL, &state);
	pw_retry_expect_failed(test, PW_KERNEL, &mark, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.pgd);
	mmap_read_lock(&init_mm);
	ret = walk_kernel_page_table_range(start, end, &ops, NULL, &state);
	mmap_read_unlock(&init_mm);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GT(test, state.pgd, 0U);
	pw_retry_expect_completed(test, PW_KERNEL, &mark);

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_KERNEL_LOCKLESS);
	ret = walk_kernel_page_table_range_lockless(start, end, &ops, NULL,
						    &state);
	pw_retry_expect_failed(test, PW_KERNEL_LOCKLESS, &mark, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.pgd);
	ret = walk_kernel_page_table_range_lockless(start, end, &ops, NULL,
						    &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GT(test, state.pgd, 0U);
	pw_retry_expect_completed(test, PW_KERNEL_LOCKLESS, &mark);

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_RANGE_DEBUG);
	ret = walk_page_range_debug(mm, 0x20000, 0x21000, &debug_ops, NULL,
				    &state);
	pw_retry_expect_failed(test, PW_RANGE_DEBUG, &mark, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.holes);

	mmap_write_lock(mm);
	mmap_write_lock_nested(&init_mm, SINGLE_DEPTH_NESTING);
	ret = walk_page_range_debug(mm, 0x20000, 0x21000, &debug_ops, NULL,
				    &state);
	mmap_write_unlock(&init_mm);
	mmap_write_unlock(mm);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GT(test, state.holes, 0U);
	pw_retry_expect_completed(test, PW_RANGE_DEBUG, &mark);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_kernel_page_table_range_lockless(start, start,
							      &ops, NULL,
							      &state));
	mmap_write_lock(mm);
	mmap_write_lock_nested(&init_mm, SINGLE_DEPTH_NESTING);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range_debug(mm, start, start, &debug_ops,
					      NULL, &state));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_range_debug(mm, start, end,
					      &debug_install_ops, NULL,
					      &state));
	mmap_write_unlock(&init_mm);
	mmap_write_unlock(mm);
}

static void pw_mapping_entry(struct kunit *test)
{
	const unsigned long length = 2 * PAGE_SIZE;
	struct pw_visit_state state;
	struct pw_retry_mark mark;
	struct mm_walk_ops ops = {
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
	};
	struct mm_walk_ops stop_ops = {
		.test_walk = pw_test_walk,
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
	};
	struct mm_walk_ops error_ops = {
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_walk_ops install_ops = {
		.install_pte = pw_install_pte,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct address_space *mapping;
	struct file *file;
	unsigned long first;
	unsigned long second;
	unsigned long first_clip;
	unsigned long second_clip;
	bool first_seen = false;
	bool second_seen = false;
	unsigned int index;
	int ret;

	file = shmem_file_setup("[page-table-walk-state]", 4 * PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	ret = kunit_add_action_or_reset(test, pw_file_put, file);
	KUNIT_ASSERT_EQ(test, 0, ret);

	first = pw_map(test, file, length, PROT_READ, MAP_SHARED, 0);
	second = pw_map(test, file, length, PROT_READ, MAP_SHARED, length);
	first_clip = first + PAGE_SIZE;
	second_clip = second + PAGE_SIZE;
	mapping = file->f_mapping;
	rust_page_table_walk_state_test_reset();
	i_mmap_lock_read(mapping);

	memset(&state, 0, sizeof(state));
	mark = pw_retry_begin(PW_MAPPING);
	ret = walk_page_mapping(mapping, 1, 2, &ops, &state);
	pw_retry_expect_failed(test, PW_MAPPING, &mark, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);

	ret = walk_page_mapping(mapping, 1, 2, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, state.pre);
	KUNIT_EXPECT_EQ(test, 2U, state.post);
	for (index = 0; index < state.pre; index++) {
		if (state.pre_start[index] == first_clip &&
		    state.pre_end[index] == first + length)
			first_seen = true;
		if (state.pre_start[index] == second &&
		    state.pre_end[index] == second_clip)
			second_seen = true;
	}
	KUNIT_EXPECT_TRUE(test, first_seen);
	KUNIT_EXPECT_TRUE(test, second_seen);
	pw_retry_expect_completed(test, PW_MAPPING, &mark);

	memset(&state, 0, sizeof(state));
	state.test_ret = 1;
	ret = walk_page_mapping(mapping, 1, 2, &stop_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.test);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);

	memset(&state, 0, sizeof(state));
	state.pre_ret = -EBUSY;
	ret = walk_page_mapping(mapping, 1, 2, &error_ops, &state);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);

	memset(&state, 0, sizeof(state));
	ret = walk_page_mapping(mapping, 1, 0, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			walk_page_mapping(mapping, 1, 2, &install_ops,
					  &state));

	i_mmap_unlock_read(mapping);
}

static void pw_hierarchy_and_install(struct kunit *test)
{
	static const unsigned long base = 0x40400000UL;
	const unsigned long end = base + PAGE_SIZE;
	struct pw_visit_state state;
	struct mm_walk_ops hole_ops = {
		.pte_entry = pw_pte_entry,
		.pte_hole = pw_pte_hole,
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_walk_ops install_ops = {
		.install_pte = pw_install_pte,
		.pte_entry = pw_pte_entry,
		.pte_hole = pw_pte_hole,
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
		.walk_lock = PGWALK_WRLOCK,
	};
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	pgd_t *pgd;
	p4d_t *p4d;
	pud_t *pud;
	pmd_t *pmd;
	pte_t expected;
	int ret;
	unsigned int page;

	pw_map_fixed(test, NULL, base, end - base,
		     PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, 0);
	mm = current->mm;
	mmap_write_lock(mm);
	vma = pw_lookup_vma(test, mm, base, end);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}

	memset(&state, 0, sizeof(state));
	state.hole_ret = -ENOMEM;
	ret = walk_page_range(mm, base, end, &hole_ops, &state);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.post);
	KUNIT_EXPECT_EQ(test, 1U, state.holes);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);

	memset(&state, 0, sizeof(state));
	ret = walk_page_range(mm, base, end, &hole_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.holes);
	KUNIT_EXPECT_EQ(test, 0, state.hole_depth[0]);
	KUNIT_EXPECT_EQ(test, base, state.hole_start[0]);
	KUNIT_EXPECT_EQ(test, end, state.hole_end[0]);

	memset(&state, 0, sizeof(state));
	pgd = pgd_offset(mm, base);
	p4d = p4d_alloc(mm, pgd, base);
	KUNIT_ASSERT_NOT_NULL(test, p4d);
	ret = walk_page_range(mm, base, end, &hole_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.holes);
	KUNIT_EXPECT_EQ(test, pw_real_depth(1), state.hole_depth[0]);

	memset(&state, 0, sizeof(state));
	pud = pud_alloc(mm, p4d, base);
	KUNIT_ASSERT_NOT_NULL(test, pud);
	ret = walk_page_range(mm, base, end, &hole_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.holes);
	KUNIT_EXPECT_EQ(test, pw_real_depth(2), state.hole_depth[0]);

	memset(&state, 0, sizeof(state));
	pmd = pmd_alloc(mm, pud, base);
	KUNIT_ASSERT_NOT_NULL(test, pmd);
	ret = walk_page_range(mm, base, end, &hole_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.holes);
	KUNIT_EXPECT_EQ(test, pw_real_depth(3), state.hole_depth[0]);

	memset(&state, 0, sizeof(state));
	state.install_ret = -ENOMEM;
	state.install_ret_at = 1;
	ret = walk_page_range_mm_unsafe(mm, base, end, &install_ops, &state);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.install);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);
	KUNIT_EXPECT_EQ(test, 1U, state.post);

	memset(&state, 0, sizeof(state));
	ret = walk_page_range_mm_unsafe(mm, base, end, &install_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 1U, state.install);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);
	KUNIT_EXPECT_EQ(test, 0U, state.holes);
	KUNIT_EXPECT_EQ(test, 1U, state.post);
	expected = pte_mkspecial(pfn_pte(page_to_pfn(ZERO_PAGE(base)),
					 vma->vm_page_prot));
	KUNIT_EXPECT_TRUE(test, pw_pte_matches(mm, base, expected));

	memset(&state, 0, sizeof(state));
	ret = walk_page_range_mm_unsafe(mm, base, end, &install_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.install);
	KUNIT_EXPECT_EQ(test, 1U, state.pte);
	KUNIT_EXPECT_EQ(test, 0U, state.holes);
	KUNIT_EXPECT_EQ(test, 1U, state.post);

	mmap_write_unlock(mm);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, end - base));

	pw_map_fixed(test, NULL, base, 2 * PAGE_SIZE,
		     PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, 0);
	mm = current->mm;
	mmap_write_lock(mm);
	vma = pw_lookup_vma(test, mm, base, base + 2 * PAGE_SIZE);
	if (!vma) {
		mmap_write_unlock(mm);
		return;
	}
	memset(&state, 0, sizeof(state));
	ret = walk_page_range_mm_unsafe(mm, base, base + 2 * PAGE_SIZE,
					&install_ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, state.install);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);
	KUNIT_EXPECT_EQ(test, 0U, state.holes);
	for (page = 0; page < 2; page++) {
		unsigned long addr = base + page * PAGE_SIZE;

		expected = pte_mkspecial(pfn_pte(page_to_pfn(ZERO_PAGE(addr)),
						 vma->vm_page_prot));
		KUNIT_EXPECT_TRUE(test,
				  pw_pte_matches(mm, addr, expected));
	}
	mmap_write_unlock(mm);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 2 * PAGE_SIZE));
}

static void pw_range_progression(struct kunit *test)
{
	static const unsigned long base = 0x40000000UL;
	static const unsigned long map_length = 2 * PUD_SIZE;
	struct pw_visit_state state;
	struct mm_walk_ops ops = {
		.pte_entry = pw_pte_entry,
		.pte_hole = pw_pte_hole,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_struct *mm;
	pgd_t *pgd;
	p4d_t *p4d;
	pud_t *pud;
	pmd_t *pmd;
	int ret;

	pw_map_fixed(test, NULL, base, map_length,
		     PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, 0);
	mm = current->mm;
	mmap_write_lock(mm);

	pgd = pgd_offset(mm, base);
	p4d = p4d_alloc(mm, pgd, base);
	KUNIT_ASSERT_NOT_NULL(test, p4d);
	pud = pud_alloc(mm, p4d, base);
	KUNIT_ASSERT_NOT_NULL(test, pud);

	memset(&state, 0, sizeof(state));
	ret = walk_page_range(mm, base, base + map_length, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, state.holes);
	KUNIT_EXPECT_EQ(test, pw_real_depth(2), state.hole_depth[0]);
	KUNIT_EXPECT_EQ(test, pw_real_depth(2), state.hole_depth[1]);
	KUNIT_EXPECT_EQ(test, base, state.hole_start[0]);
	KUNIT_EXPECT_EQ(test, base + PUD_SIZE, state.hole_end[0]);
	KUNIT_EXPECT_EQ(test, base + PUD_SIZE, state.hole_start[1]);
	KUNIT_EXPECT_EQ(test, base + map_length, state.hole_end[1]);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);

	pmd = pmd_alloc(mm, pud, base);
	KUNIT_ASSERT_NOT_NULL(test, pmd);
	memset(&state, 0, sizeof(state));
	ret = walk_page_range(mm, base, base + 2 * PMD_SIZE, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, state.holes);
	KUNIT_EXPECT_EQ(test, pw_real_depth(3), state.hole_depth[0]);
	KUNIT_EXPECT_EQ(test, pw_real_depth(3), state.hole_depth[1]);
	KUNIT_EXPECT_EQ(test, base, state.hole_start[0]);
	KUNIT_EXPECT_EQ(test, base + PMD_SIZE, state.hole_end[0]);
	KUNIT_EXPECT_EQ(test, base + PMD_SIZE, state.hole_start[1]);
	KUNIT_EXPECT_EQ(test, base + 2 * PMD_SIZE, state.hole_end[1]);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);

	KUNIT_ASSERT_EQ(test, 0, __pte_alloc(mm, pmd));
	memset(&state, 0, sizeof(state));
	ret = walk_page_range(mm, base, base + 2 * PAGE_SIZE, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.holes);
	KUNIT_EXPECT_EQ(test, 2U, state.pte);

	mmap_write_unlock(mm);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, map_length));
}

static void pw_actions_and_errors(struct kunit *test)
{
	static const unsigned long base = 0x40800000UL;
	const unsigned long length = 2 * PAGE_SIZE;
	const unsigned long end = base + length;
	struct pw_visit_state state;
	struct mm_walk_ops ops = {
		.pud_entry = pw_pud_entry,
		.pmd_entry = pw_pmd_entry,
		.pte_entry = pw_pte_entry,
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	int ret;

	pw_map_fixed(test, NULL, base, length, PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE, 0);
	mm = current->mm;
	mmap_read_lock(mm);
	vma = pw_lookup_vma(test, mm, base, end);
	if (!vma) {
		mmap_read_unlock(mm);
		return;
	}

	memset(&state, 0, sizeof(state));
	state.pmd_again_once = 1;
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, state.pmd);
	KUNIT_EXPECT_EQ(test, 2U, state.pte);

	memset(&state, 0, sizeof(state));
	state.pmd_continue = 1;
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pmd);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);

	memset(&state, 0, sizeof(state));
	state.pud_again_once = 1;
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, state.pud_entries);
	KUNIT_EXPECT_EQ(test, 1U, state.pmd);
	KUNIT_EXPECT_EQ(test, 2U, state.pte);

	memset(&state, 0, sizeof(state));
	state.pud_continue = 1;
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pud_entries);
	KUNIT_EXPECT_EQ(test, 0U, state.pmd);
	KUNIT_EXPECT_EQ(test, 0U, state.pte);

	memset(&state, 0, sizeof(state));
	state.pte_ret = -EIO;
	state.pte_ret_at = 2;
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 2U, state.pte);
	KUNIT_EXPECT_EQ(test, 1U, state.post);

	memset(&state, 0, sizeof(state));
	state.pre_ret = -EBUSY;
	ret = walk_page_range_vma(vma, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);

	ops.test_walk = pw_test_walk;
	memset(&state, 0, sizeof(state));
	state.test_ret = 1;
	ret = walk_page_range(mm, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.test);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);

	memset(&state, 0, sizeof(state));
	state.test_ret = -EACCES;
	ret = walk_page_range(mm, base, end, &ops, &state);
	KUNIT_EXPECT_EQ(test, -EACCES, ret);
	KUNIT_EXPECT_EQ(test, 1U, state.test);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.post);

	mmap_read_unlock(mm);
}

#ifdef CONFIG_HUGETLB_PAGE
static void pw_hugetlb_routing(struct kunit *test)
{
	const unsigned long size = huge_page_size(&default_hstate);
	const unsigned long length = 2 * size;
	struct file *file;
	struct pw_visit_state state;
	struct page *page;
	struct vm_area_struct *vma;
	struct mm_walk_ops ops = {
		.hugetlb_entry = pw_hugetlb_entry,
		.pte_hole = pw_pte_hole,
		.pre_vma = pw_pre_vma,
		.post_vma = pw_post_vma,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_walk_ops install_ops = {
		.install_pte = pw_install_pte,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct mm_struct *mm;
	unsigned long base;
	long pinned;
	int ret;

	KUNIT_ASSERT_EQ(test, size, PMD_SIZE);
	if (!default_hstate.nr_huge_pages)
		kunit_skip(test, "requires preallocated 2 MiB huge pages");
	file = hugetlb_file_setup(HUGETLB_ANON_FILE, length,
				  mk_vma_flags(VMA_NORESERVE_BIT),
				  HUGETLB_ANONHUGE_INODE,
				  huge_page_shift(&default_hstate));
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(test, pw_file_put, file));
	base = pw_map(test, file, length, PROT_READ | PROT_WRITE,
		      MAP_PRIVATE | MAP_ANONYMOUS | MAP_HUGETLB | MAP_HUGE_2MB,
		      0);
	mm = current->mm;

	mmap_read_lock(mm);
	vma = find_vma(mm, base);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	KUNIT_EXPECT_TRUE(test, is_vm_hugetlb_page(vma));
	memset(&state, 0, sizeof(state));
	ret = walk_page_range_vma(vma, base, base + length, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.hugetlb);
	KUNIT_EXPECT_EQ(test, 2U, state.holes);
	KUNIT_EXPECT_EQ(test, -1, state.hole_depth[0]);
	KUNIT_EXPECT_EQ(test, base, state.hole_start[0]);
	KUNIT_EXPECT_EQ(test, base + size, state.hole_end[0]);
	KUNIT_EXPECT_EQ(test, base + size, state.hole_start[1]);
	KUNIT_EXPECT_EQ(test, base + length, state.hole_end[1]);

	memset(&state, 0, sizeof(state));
	ret = walk_page_range_vma_unsafe(vma, base, base + length,
					 &install_ops, &state);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, 0U, state.pre);
	KUNIT_EXPECT_EQ(test, 0U, state.install);
	mmap_read_unlock(mm);

	pinned = pin_user_pages_unlocked(base, 1, &page, FOLL_WRITE);
	KUNIT_ASSERT_EQ(test, 1L, pinned);
	unpin_user_page(page);

	mmap_read_lock(mm);
	memset(&state, 0, sizeof(state));
	ret = walk_page_range_vma(vma, base, base + length, &ops, &state);
	KUNIT_EXPECT_EQ(test, 0, ret);
	/*
	 * hugetlb_walk() returns a PMD slot once the table exists, including
	 * for the still-empty second slot. The callback sees both slots and
	 * remains responsible for classifying their values.
	 */
	KUNIT_EXPECT_EQ(test, 2U, state.hugetlb);
	KUNIT_EXPECT_EQ(test, 0U, state.holes);
	KUNIT_EXPECT_EQ(test, base, state.hugetlb_start[0]);
	KUNIT_EXPECT_EQ(test, base + size, state.hugetlb_end[0]);
	KUNIT_EXPECT_EQ(test, base + size, state.hugetlb_start[1]);
	KUNIT_EXPECT_EQ(test, base + length, state.hugetlb_end[1]);
	mmap_read_unlock(mm);
}
#endif

static int pw_worker_fn(void *data)
{
	struct pw_worker *worker = data;
	struct mm_walk_ops ops = {
		.pmd_entry = pw_pmd_entry,
		.pte_entry = pw_pte_entry,
		.walk_lock = PGWALK_RDLOCK,
	};
	struct pw_visit_state state;
	struct vm_area_struct *vma;
	unsigned int iteration;
	int ret;

	memset(&state, 0, sizeof(state));
	kthread_use_mm(worker->mm);
	for (iteration = 0; iteration < PW_ITERATIONS; iteration++) {
		mmap_read_lock(worker->mm);
		vma = find_vma(worker->mm, worker->start);
		if (!vma || vma->vm_start > worker->start ||
		    vma->vm_end < worker->end) {
			worker->error = -ENOENT;
			mmap_read_unlock(worker->mm);
			break;
		}

		ret = walk_page_range_mm_unsafe(worker->mm, worker->start,
						worker->end, &ops, &state);
		if (ret) {
			worker->error = ret;
			mmap_read_unlock(worker->mm);
			break;
		}
		ret = walk_page_range(worker->mm, worker->start, worker->end,
				      &ops, &state);
		if (ret) {
			worker->error = ret;
			mmap_read_unlock(worker->mm);
			break;
		}
		ret = walk_page_range_vma_unsafe(vma, worker->start,
						 worker->end, &ops, &state);
		if (ret) {
			worker->error = ret;
			mmap_read_unlock(worker->mm);
			break;
		}
		ret = walk_page_range_vma(vma, worker->start, worker->end,
					  &ops, &state);
		if (ret) {
			worker->error = ret;
			mmap_read_unlock(worker->mm);
			break;
		}
		ret = walk_page_vma(vma, &ops, &state);
		if (ret) {
			worker->error = ret;
			mmap_read_unlock(worker->mm);
			break;
		}
		mmap_read_unlock(worker->mm);
		cond_resched();
	}
	kthread_unuse_mm(worker->mm);
	complete(&worker->done);
	return 0;
}

static void pw_concurrent(struct kunit *test)
{
	static const unsigned int entries[] = {
		PW_RANGE_UNSAFE,
		PW_RANGE,
		PW_VMA_RANGE_UNSAFE,
		PW_VMA_RANGE,
		PW_VMA,
	};
	static const unsigned long base = 0x40a00000UL;
	const unsigned long end = base + 2 * PAGE_SIZE;
	struct pw_retry_mark marks[ARRAY_SIZE(entries)];
	struct pw_worker workers[PW_WORKERS];
	struct task_struct *tasks[PW_WORKERS];
	u32 failures;
	unsigned int entry;
	unsigned int worker;
	unsigned long timeout;

	pw_map_fixed(test, NULL, base, end - base, PROT_READ | PROT_WRITE,
		     MAP_PRIVATE | MAP_ANONYMOUS | MAP_POPULATE, 0);
	rust_page_table_walk_state_test_reset();
	failures = rust_page_table_walk_state_test_failures();
	for (entry = 0; entry < ARRAY_SIZE(entries); entry++)
		marks[entry] = (struct pw_retry_mark) {
			.entry = pw_count(entries[entry], PW_ENTRY),
			.complete = pw_count(entries[entry], PW_COMPLETE),
		};

	for (worker = 0; worker < PW_WORKERS; worker++) {
		workers[worker].mm = current->mm;
		workers[worker].start = base;
		workers[worker].end = end;
		workers[worker].error = 0;
		init_completion(&workers[worker].done);
		tasks[worker] = kthread_run(pw_worker_fn, &workers[worker],
					    "page-walk-%u", worker);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[worker]));
	}

	for (worker = 0; worker < PW_WORKERS; worker++) {
		timeout = wait_for_completion_timeout(&workers[worker].done,
						      PW_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0, workers[worker].error);
	}
	for (entry = 0; entry < ARRAY_SIZE(entries); entry++) {
		u32 calls = PW_WORKERS * PW_ITERATIONS;

		KUNIT_EXPECT_EQ(test, marks[entry].entry + calls,
				pw_count(entries[entry], PW_ENTRY));
		KUNIT_EXPECT_EQ(test, marks[entry].complete + calls,
				pw_count(entries[entry], PW_COMPLETE));
	}
	KUNIT_EXPECT_EQ(test, failures,
			rust_page_table_walk_state_test_failures());
}

static struct kunit_case pw_test_cases[] = {
	KUNIT_CASE(pw_range_entries),
	KUNIT_CASE(pw_vma_entries),
	KUNIT_CASE(pw_kernel_entries),
	KUNIT_CASE(pw_mapping_entry),
	KUNIT_CASE(pw_hierarchy_and_install),
	KUNIT_CASE(pw_range_progression),
	KUNIT_CASE(pw_actions_and_errors),
#ifdef CONFIG_HUGETLB_PAGE
	KUNIT_CASE(pw_hugetlb_routing),
#endif
	KUNIT_CASE(pw_concurrent),
	{}
};

static struct kunit_suite pw_test_suite = {
	.name = "page-table-walk-state",
	.test_cases = pw_test_cases,
};

kunit_test_suite(pw_test_suite);

MODULE_DESCRIPTION("KUnit tests for direct native page-table walk entries");
MODULE_LICENSE("GPL");
