// SPDX-License-Identifier: GPL-2.0

#include <linux/mm.h>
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
