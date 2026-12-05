// SPDX-License-Identifier: GPL-2.0

#include <linux/mm.h>
#include <linux/folio-page-cache-state-rust-helpers.h>
#include <linux/page-flags.h>
#include <linux/pagemap.h>
#include <linux/sched/mm.h>

__rust_helper void rust_helper_mmgrab(struct mm_struct *mm)
{
	mmgrab(mm);
}

__rust_helper void rust_helper_mmdrop(struct mm_struct *mm)
{
	mmdrop(mm);
}

__rust_helper void rust_helper_mmget(struct mm_struct *mm)
{
	mmget(mm);
}

__rust_helper bool rust_helper_mmget_not_zero(struct mm_struct *mm)
{
	return mmget_not_zero(mm);
}

__rust_helper void rust_helper_mmap_read_lock(struct mm_struct *mm)
{
	mmap_read_lock(mm);
}

__rust_helper bool rust_helper_mmap_read_trylock(struct mm_struct *mm)
{
	return mmap_read_trylock(mm);
}

__rust_helper void rust_helper_mmap_read_unlock(struct mm_struct *mm)
{
	mmap_read_unlock(mm);
}

__rust_helper struct vm_area_struct *
rust_helper_vma_lookup(struct mm_struct *mm, unsigned long addr)
{
	return vma_lookup(mm, addr);
}

__rust_helper void rust_helper_vma_end_read(struct vm_area_struct *vma)
{
	vma_end_read(vma);
}

#ifdef CONFIG_RUST_MM_LIFETIME_STATE

__rust_helper unsigned long *rust_helper_mm_flags_bitmap(struct mm_struct *mm)
{
	return ACCESS_PRIVATE(&mm->flags, __mm_flags);
}

__rust_helper const unsigned long *
rust_helper_mm_flags_bitmap_const(const struct mm_struct *mm)
{
	return ACCESS_PRIVATE(&mm->flags, __mm_flags);
}

#endif /* CONFIG_RUST_MM_LIFETIME_STATE */

#ifdef CONFIG_RUST_VMA_STATE

__rust_helper void
rust_helper_vma_init_anon_vma_chain(struct vm_area_struct *vma)
{
	INIT_LIST_HEAD(&vma->anon_vma_chain);
}

__rust_helper void rust_helper_vma_lock_init(struct vm_area_struct *vma)
{
	vma_lock_init(vma, false);
}

__rust_helper void rust_helper_vma_warn_softdirty(unsigned long flags)
{
	VM_WARN_ON_ONCE(!pgtable_supports_soft_dirty() &&
			(flags & VM_SOFTDIRTY));
}

__rust_helper void
rust_helper_vma_assert_write_locked(struct vm_area_struct *vma)
{
	vma_assert_write_locked(vma);
}

__rust_helper void rust_helper_vma_start_write(struct vm_area_struct *vma)
{
	vma_start_write(vma);
}

__rust_helper unsigned long *
rust_helper_vma_flags_bitmap(struct vm_area_struct *vma)
{
	return vma->flags.__vma_flags;
}

__rust_helper const unsigned long *
rust_helper_vma_flags_bitmap_const(const struct vm_area_struct *vma)
{
	return vma->flags.__vma_flags;
}

__rust_helper const unsigned long *
rust_helper_vma_mask_bitmap(const vma_flags_t *flags)
{
	return flags->__vma_flags;
}

__rust_helper void
rust_helper_vma_overwrite_word_once(struct vm_area_struct *vma,
				    unsigned long value)
{
	vma_flags_overwrite_word_once(&vma->flags, value);
}

#endif /* CONFIG_RUST_VMA_STATE */

#ifdef CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE

__rust_helper unsigned long
rust_helper_buddy_zone_allocator_page_address(const struct page *page)
{
	return (unsigned long)page_address(page);
}

#endif /* CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE */

#ifdef CONFIG_RUST_FOLIO_PAGE_CACHE_STATE

__rust_helper bool
rust_helper_folio_page_cache_is_slab(const struct folio *folio)
{
	return folio_test_slab(folio);
}

__rust_helper bool
rust_helper_folio_page_cache_is_swapcache(const struct folio *folio)
{
	return folio_test_swapcache(folio);
}

__rust_helper struct address_space *
rust_helper_folio_page_cache_raw_mapping(const struct folio *folio)
{
	return folio->mapping;
}

__rust_helper struct inode *
rust_helper_folio_page_cache_mapping_host(const struct address_space *mapping)
{
	return mapping->host;
}

__rust_helper unsigned int
rust_helper_folio_page_cache_max_order(const struct address_space *mapping)
{
	return mapping_max_folio_order(mapping);
}

__rust_helper unsigned int
rust_helper_folio_page_cache_min_order(const struct address_space *mapping)
{
	return mapping_min_folio_order(mapping);
}

__rust_helper void rust_helper_folio_page_cache_warn_large_anon(
	const struct address_space *mapping)
{
	VM_WARN_ONCE((unsigned long)mapping & FOLIO_MAPPING_ANON,
		     "Anonymous mapping always supports large folio");
}

#ifdef CONFIG_TRANSPARENT_HUGEPAGE

__rust_helper unsigned int rust_helper_folio_page_cache_pmd_order(void)
{
	return PMD_ORDER;
}

__rust_helper void
rust_helper_folio_page_cache_warn_pmd_anon(const struct address_space *mapping)
{
	VM_WARN_ON_ONCE((unsigned long)mapping & FOLIO_MAPPING_ANON);
}

#endif /* CONFIG_TRANSPARENT_HUGEPAGE */

#endif /* CONFIG_RUST_FOLIO_PAGE_CACHE_STATE */
