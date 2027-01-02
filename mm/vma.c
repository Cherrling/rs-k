// SPDX-License-Identifier: GPL-2.0-or-later

/*
 * VMA-specific functions.
 */

/*
 * To allow for userland testing we place internal dependencies in
 * vma_internal.h and external VMA API declarations in vma.h.
 */
#include "vma_internal.h"
#include "vma.h"
#include <linux/mmap-region-complete-rust.h>
#include <linux/mmap-region-create-rust.h>
#include <linux/mmap-region-file-rust.h>
#include <linux/mmap-region-new-vma-rust.h>
#include <linux/mmap-region-prepare-rust.h>
#include <linux/mmap-region-rust.h>
#include <linux/mmap-region-setup-rust.h>
#include <linux/vma-copy-rust.h>
#include <linux/vma-merge-compat-rust.h>
#include <linux/vma-merge-existing-rust.h>
#include <linux/vma-merge-new-range-rust.h>
#include <linux/vma-modify-rust.h>
#include <linux/vma-modify-state-rust.h>
#include <linux/vma-munmap-complete-rust.h>
#include <linux/vma-munmap-gather-rust.h>
#include <linux/vma-prepare-complete-rust.h>
#include <linux/vma-region-teardown-rust.h>
#include <linux/vma-resize-rust.h>
#include <linux/vma-split-rust.h>
#include <linux/vma-unmap-rust.h>
#include <linux/anon-vma-state-rust.h>

struct rust_vma_munmap_align_state {
	struct mm_struct *mm;
	struct maple_tree mt_detach;
	struct ma_state mas_detach;
	struct vma_munmap_struct vms;
};

struct mmap_state {
	struct mm_struct *mm;
	struct vma_iterator *vmi;

	unsigned long addr;
	unsigned long end;
	pgoff_t pgoff;
	pgoff_t anon_pgoff;
	unsigned long pglen;
	union {
		vm_flags_t vm_flags;
		vma_flags_t vma_flags;
	};
	struct file *file;
	pgprot_t page_prot;

	/* User-defined fields, perhaps updated by .mmap_prepare(). */
	const struct vm_operations_struct *vm_ops;
	void *vm_private_data;

	unsigned long charged;

	struct vm_area_struct *prev;
	struct vm_area_struct *next;

	/* Unmapping state. */
	struct vma_munmap_struct vms;
	struct ma_state mas_detach;
	struct maple_tree mt_detach;

	/* Determine if we can check KSM flags early in mmap() logic. */
	bool check_ksm_early :1;
	/* If .mmap_prepare changed the file, we don't need to pin. */
	bool file_doesnt_need_get :1;
};

#define MMAP_STATE(name, mm_, vmi_, addr_, len_, pgoff_, anon_pgoff_, vma_flags_, file_) \
	struct mmap_state name = {					\
		.mm = mm_,						\
		.vmi = vmi_,						\
		.addr = addr_,						\
		.end = (addr_) + (len_),				\
		.pgoff = pgoff_,					\
		.anon_pgoff = anon_pgoff_,				\
		.pglen = PHYS_PFN(len_),				\
		.vma_flags = vma_flags_,				\
		.file = file_,						\
		.page_prot = vma_flags_to_page_prot(vma_flags_),	\
	}

#define VMG_MMAP_STATE(name, map_, vma_)				\
	struct vma_merge_struct name = {				\
		.mm = (map_)->mm,					\
		.vmi = (map_)->vmi,					\
		.start = (map_)->addr,					\
		.end = (map_)->end,					\
		.vma_flags = (map_)->vma_flags,				\
		.pgoff = (map_)->pgoff,					\
		.anon_pgoff = (map_)->anon_pgoff,			\
		.file = (map_)->file,					\
		.prev = (map_)->prev,					\
		.middle = vma_,						\
		.next = (vma_) ? NULL : (map_)->next,			\
		.state = VMA_MERGE_START,				\
	}

static void __vma_set_range(struct vm_area_struct *vma, unsigned long start,
			    unsigned long end)
{
	vma->vm_start = start;
	vma->vm_end = end;
}

static void vma_set_range(struct vm_area_struct *vma, unsigned long start,
			  unsigned long end, pgoff_t pgoff, pgoff_t anon_pgoff)
{
	__vma_set_range(vma, start, end);
	vma_set_pgoff(vma, pgoff);
	vma_set_anon_pgoff(vma, anon_pgoff);
}

#ifndef CONFIG_RUST_VMA_MERGE_COMPAT

/* Was this VMA ever forked from a parent, i.e. maybe contains CoW mappings? */
static bool vma_is_fork_child(struct vm_area_struct *vma)
{
	/*
	 * The list_is_singular() test is to avoid merging VMA cloned from
	 * parents. This can improve scalability caused by the anon_vma root
	 * lock.
	 */
	return vma && vma->anon_vma && !list_is_singular(&vma->anon_vma_chain);
}

static inline bool is_mergeable_vma(struct vma_merge_struct *vmg, bool merge_next)
{
	struct vm_area_struct *vma = merge_next ? vmg->next : vmg->prev;
	vma_flags_t diff;

	if (!mpol_equal(vmg->policy, vma_policy(vma)))
		return false;

	diff = vma_flags_diff_pair(&vma->flags, &vmg->vma_flags);
	vma_flags_clear_mask(&diff, VMA_IGNORE_MERGE_FLAGS);

	if (!vma_flags_empty(&diff))
		return false;
	if (vma->vm_file != vmg->file)
		return false;
	if (!is_mergeable_vm_userfaultfd_ctx(vma, vmg->uffd_ctx))
		return false;
	if (!anon_vma_name_eq(anon_vma_name(vma), vmg->anon_name))
		return false;
	return true;
}

static bool is_mergeable_anon_vma(struct vma_merge_struct *vmg, bool merge_next)
{
	struct vm_area_struct *tgt = merge_next ? vmg->next : vmg->prev;
	struct vm_area_struct *src = vmg->middle; /* existing merge case. */
	struct anon_vma *tgt_anon = tgt->anon_vma;
	struct anon_vma *src_anon = vmg->anon_vma;

	/*
	 * We _can_ have !src, vmg->anon_vma via copy_vma(). In this instance we
	 * will remove the existing VMA's anon_vma's so there's no scalability
	 * concerns.
	 */
	VM_WARN_ON(src && src_anon != src->anon_vma);

	/* Case 1 - we will dup_anon_vma() from src into tgt. */
	if (!tgt_anon && src_anon) {
		struct vm_area_struct *copied_from = vmg->copied_from;

		if (vma_is_fork_child(src))
			return false;
		if (vma_is_fork_child(copied_from))
			return false;

		return true;
	}
	/* Case 2 - we will simply use tgt's anon_vma. */
	if (tgt_anon && !src_anon)
		return !vma_is_fork_child(tgt);
	/* Case 3 - the anon_vma's are already shared. */
	return src_anon == tgt_anon;
}

#endif /* CONFIG_RUST_VMA_MERGE_COMPAT */

/*
 * init_multi_vma_prep() - Initializer for struct vma_prepare
 * @vp: The vma_prepare struct
 * @vma: The vma that will be altered once locked
 * @vmg: The merge state that will be used to determine adjustment and VMA
 *       removal.
 */
#ifdef CONFIG_RUST_VMA_PREPARE_COMPLETE

static void init_multi_vma_prep(struct vma_prepare *vp,
				struct vm_area_struct *vma,
				struct vma_merge_struct *vmg)
{
	rust_vma_init_prepare(vp, vma, vmg);
}

#else

static void init_multi_vma_prep(struct vma_prepare *vp,
				struct vm_area_struct *vma,
				struct vma_merge_struct *vmg)
{
	struct vm_area_struct *adjust;
	struct vm_area_struct **remove = &vp->remove;

	memset(vp, 0, sizeof(struct vma_prepare));
	vp->vma = vma;
	vp->anon_vma = vma->anon_vma;

	if (vmg && vmg->__remove_middle) {
		*remove = vmg->middle;
		remove = &vp->remove2;
	}
	if (vmg && vmg->__remove_next)
		*remove = vmg->next;

	if (vmg && vmg->__adjust_middle_start)
		adjust = vmg->middle;
	else if (vmg && vmg->__adjust_next_start)
		adjust = vmg->next;
	else
		adjust = NULL;

	vp->adj_next = adjust;
	if (!vp->anon_vma && adjust)
		vp->anon_vma = adjust->anon_vma;

	VM_WARN_ON(vp->anon_vma && adjust && adjust->anon_vma &&
		   vp->anon_vma != adjust->anon_vma);

	vp->file = vma->vm_file;
	if (vp->file)
		vp->mapping = vma->vm_file->f_mapping;

	if (vmg && vmg->skip_vma_uprobe)
		vp->skip_vma_uprobe = true;
}

#endif /* CONFIG_RUST_VMA_PREPARE_COMPLETE */

#ifndef CONFIG_RUST_VMA_MERGE_COMPAT

/*
 * Does this merge require that adjacent VMAs must have adjacent anonymous page
 * offsets in addition to having adjacent vma->vm_pgoff?
 *
 * This is only required for MAP_PRIVATE-file backed mappings as the page offset
 * for pure anonymous VMAs is equal to the anonymous page offset.
 *
 * Read-only shared mappings (with VMA_SHARED_BIT cleared) are always unfaulted
 * so automatically have correct anonymous page offset (as it is always updated
 * on remap).
 *
 * 'Special' mappings in the sense of VDSO, VVAR etc. have !file but would in
 * any case not be candidates for merge nor be mergeable.
 */
static bool needs_adjacent_anon_pgoff(const struct vma_merge_struct *vmg)
{
	return vmg->file && vma_flags_is_cow_mapping(&vmg->vma_flags);
}

/*
 * Return true if we can merge this (vma_flags,anon_vma,file,vm_pgoff)
 * in front of (at a lower virtual address and file offset than) the vma.
 *
 * We cannot merge two vmas if they have differently assigned (non-NULL)
 * anon_vmas, nor if same anon_vma is assigned but offsets incompatible.
 *
 * We don't check here for the merged mmap wrapping around the end of pagecache
 * indices (16TB on ia32) because do_mmap() does not permit mmap's which
 * wrap, nor mmaps which cover the final page at index -1UL.
 *
 * We assume the vma may be removed as part of the merge.
 */
static bool can_vma_merge_before(struct vma_merge_struct *vmg)
{
	if (!is_mergeable_vma(vmg, /* merge_next = */ true))
		return false;
	if (!is_mergeable_anon_vma(vmg, /* merge_next = */ true))
		return false;
	if (vmg_end_pgoff(vmg) != vma_start_pgoff(vmg->next))
		return false;
	if (needs_adjacent_anon_pgoff(vmg) &&
	    vmg_end_anon_pgoff(vmg) != vma_start_anon_pgoff(vmg->next))
		return false;
	return true;
}

/*
 * Return true if we can merge this (vma_flags,anon_vma,file,vm_pgoff)
 * beyond (at a higher virtual address and file offset than) the vma.
 *
 * We cannot merge two vmas if they have differently assigned (non-NULL)
 * anon_vmas, nor if same anon_vma is assigned but offsets incompatible.
 *
 * We assume that vma is not removed as part of the merge.
 */
static bool can_vma_merge_after(struct vma_merge_struct *vmg)
{
	if (!is_mergeable_vma(vmg, /* merge_next = */ false))
		return false;
	if (!is_mergeable_anon_vma(vmg, /* merge_next = */ false))
		return false;
	if (vma_end_pgoff(vmg->prev) != vmg_start_pgoff(vmg))
		return false;
	if (needs_adjacent_anon_pgoff(vmg) &&
	    vma_end_anon_pgoff(vmg->prev) != vmg_start_anon_pgoff(vmg))
		return false;
	return true;
}

#endif /* CONFIG_RUST_VMA_MERGE_COMPAT */

static void __vma_link_file(struct vm_area_struct *vma,
			    struct address_space *mapping)
{
	if (vma_is_shared_maywrite(vma))
		mapping_allow_writable(mapping);

	flush_dcache_mmap_lock(mapping);
	mapping_rmap_tree_insert(vma, mapping);
	flush_dcache_mmap_unlock(mapping);
}

/*
 * Requires inode->i_mapping->i_mmap_rwsem
 */
static void __remove_shared_vm_struct(struct vm_area_struct *vma,
				      struct address_space *mapping)
{
	if (vma_is_shared_maywrite(vma))
		mapping_unmap_writable(mapping);

	flush_dcache_mmap_lock(mapping);
	mapping_rmap_tree_remove(vma, mapping);
	flush_dcache_mmap_unlock(mapping);
}

/*
 * vma has some anon_vma assigned, and is already inserted on that
 * anon_vma's interval trees.
 *
 * Before updating the vma's vm_start / vm_end / vm_pgoff fields, the
 * vma must be removed from the anon_vma's interval trees using
 * anon_rmap_tree_pre_update_vma().
 *
 * After the update, the vma will be reinserted using
 * anon_rmap_tree_post_update_vma().
 *
 * The entire update must be protected by exclusive mmap_lock and by
 * the root anon_vma's mutex.
 */
static void
anon_rmap_tree_pre_update_vma(struct vm_area_struct *vma)
{
	struct anon_vma_chain *avc;

	list_for_each_entry(avc, &vma->anon_vma_chain, same_vma)
		anon_rmap_tree_remove(avc, avc->anon_vma);
}

static void
anon_rmap_tree_post_update_vma(struct vm_area_struct *vma)
{
	struct anon_vma_chain *avc;

	list_for_each_entry(avc, &vma->anon_vma_chain, same_vma)
		anon_rmap_tree_insert(avc, avc->anon_vma);
}

/*
 * vma_prepare() - Helper function for handling locking VMAs prior to altering
 * @vp: The initialized vma_prepare struct
 */
#ifdef CONFIG_RUST_VMA_PREPARE_COMPLETE

static void vma_prepare(struct vma_prepare *vp)
{
	rust_vma_prepare(vp);
}

#else

static void vma_prepare(struct vma_prepare *vp)
{
	if (vp->file) {
		uprobe_munmap(vp->vma, vp->vma->vm_start, vp->vma->vm_end);

		if (vp->adj_next)
			uprobe_munmap(vp->adj_next, vp->adj_next->vm_start,
				      vp->adj_next->vm_end);

		i_mmap_lock_write(vp->mapping);
		if (vp->insert && vp->insert->vm_file) {
			/*
			 * Put into interval tree now, so instantiated pages
			 * are visible to arm/parisc __flush_dcache_page
			 * throughout; but we cannot insert into address
			 * space until vma start or end is updated.
			 */
			__vma_link_file(vp->insert,
					vp->insert->vm_file->f_mapping);
		}
	}

	if (vp->anon_vma) {
		anon_vma_lock_write(vp->anon_vma);
		anon_rmap_tree_pre_update_vma(vp->vma);
		if (vp->adj_next)
			anon_rmap_tree_pre_update_vma(vp->adj_next);
	}

	if (vp->file) {
		flush_dcache_mmap_lock(vp->mapping);
		mapping_rmap_tree_remove(vp->vma, vp->mapping);
		if (vp->adj_next)
			mapping_rmap_tree_remove(vp->adj_next, vp->mapping);
	}

}

#endif /* CONFIG_RUST_VMA_PREPARE_COMPLETE */

/*
 * vma_complete- Helper function for handling the unlocking after altering VMAs,
 * or for inserting a VMA.
 *
 * @vp: The vma_prepare struct
 * @vmi: The vma iterator
 * @mm: The mm_struct
 */
#ifdef CONFIG_RUST_VMA_PREPARE_COMPLETE

static void vma_complete(struct vma_prepare *vp, struct vma_iterator *vmi,
			 struct mm_struct *mm)
{
	rust_vma_complete(vp, vmi, mm);
}

#else

static void vma_complete(struct vma_prepare *vp, struct vma_iterator *vmi,
			 struct mm_struct *mm)
{
	if (vp->file) {
		if (vp->adj_next)
			mapping_rmap_tree_insert(vp->adj_next, vp->mapping);
		mapping_rmap_tree_insert(vp->vma, vp->mapping);
		flush_dcache_mmap_unlock(vp->mapping);
	}

	if (vp->remove && vp->file) {
		__remove_shared_vm_struct(vp->remove, vp->mapping);
		if (vp->remove2)
			__remove_shared_vm_struct(vp->remove2, vp->mapping);
	} else if (vp->insert) {
		/*
		 * split_vma has split insert from vma, and needs
		 * us to insert it before dropping the locks
		 * (it may either follow vma or precede it).
		 */
		vma_iter_store_new(vmi, vp->insert);
		mm->map_count++;
	}

	if (vp->anon_vma) {
		anon_rmap_tree_post_update_vma(vp->vma);
		if (vp->adj_next)
			anon_rmap_tree_post_update_vma(vp->adj_next);
		anon_vma_unlock_write(vp->anon_vma);
	}

	if (vp->file) {
		i_mmap_unlock_write(vp->mapping);

		if (!vp->skip_vma_uprobe) {
			uprobe_mmap(vp->vma);

			if (vp->adj_next)
				uprobe_mmap(vp->adj_next);
		}
	}

	if (vp->remove) {
again:
		vma_mark_detached(vp->remove);
		if (vp->file) {
			uprobe_munmap(vp->remove, vp->remove->vm_start,
				      vp->remove->vm_end);
			fput(vp->file);
		}
		if (vp->remove->anon_vma)
			unlink_anon_vmas(vp->remove);
		mm->map_count--;
		mpol_put(vma_policy(vp->remove));
		if (!vp->remove2)
			WARN_ON_ONCE(vp->vma->vm_end < vp->remove->vm_end);
		vm_area_free(vp->remove);

		/*
		 * In mprotect's case 6 (see comments on vma_merge),
		 * we are removing both mid and next vmas
		 */
		if (vp->remove2) {
			vp->remove = vp->remove2;
			vp->remove2 = NULL;
			goto again;
		}
	}
	if (vp->insert && vp->file)
		uprobe_mmap(vp->insert);
}

#endif /* CONFIG_RUST_VMA_PREPARE_COMPLETE */

#ifdef CONFIG_RUST_VMA_PREPARE_COMPLETE

bool rust_helper_vma_init_prepare_remove_middle(struct vma_merge_struct *vmg)
{
	return vmg->__remove_middle;
}

bool rust_helper_vma_init_prepare_remove_next(struct vma_merge_struct *vmg)
{
	return vmg->__remove_next;
}

bool rust_helper_vma_init_prepare_adjust_middle(struct vma_merge_struct *vmg)
{
	return vmg->__adjust_middle_start;
}

bool rust_helper_vma_init_prepare_adjust_next(struct vma_merge_struct *vmg)
{
	return vmg->__adjust_next_start;
}

struct vm_area_struct *
rust_helper_vma_init_prepare_middle(struct vma_merge_struct *vmg)
{
	return vmg->middle;
}

struct vm_area_struct *
rust_helper_vma_init_prepare_next(struct vma_merge_struct *vmg)
{
	return vmg->next;
}

struct file *
rust_helper_vma_init_prepare_vma_file(struct vm_area_struct *vma)
{
	return vma->vm_file;
}

struct address_space *
rust_helper_vma_init_prepare_vma_mapping(struct vm_area_struct *vma)
{
	return vma->vm_file->f_mapping;
}

void rust_helper_vma_init_prepare_warn_anon(struct vma_prepare *vp)
{
	struct vm_area_struct *adjust = vp->adj_next;

	VM_WARN_ON(vp->anon_vma && adjust && adjust->anon_vma &&
		   vp->anon_vma != adjust->anon_vma);
}

bool rust_helper_vma_init_prepare_skip_uprobe(struct vma_merge_struct *vmg)
{
	return vmg->skip_vma_uprobe;
}

unsigned long
rust_helper_vma_prepare_vma_start(struct vm_area_struct *vma)
{
	return vma->vm_start;
}

unsigned long
rust_helper_vma_prepare_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

void rust_helper_vma_prepare_uprobe_munmap(struct vm_area_struct *vma,
					   unsigned long start,
					   unsigned long end)
{
	uprobe_munmap(vma, start, end);
}

void rust_helper_vma_prepare_immap_lock_write(struct address_space *mapping)
{
	i_mmap_lock_write(mapping);
}

void rust_helper_vma_prepare_link_file(struct vm_area_struct *vma,
				       struct address_space *mapping)
{
	__vma_link_file(vma, mapping);
}

void rust_helper_vma_prepare_anon_lock_write(struct anon_vma *anon_vma)
{
	anon_vma_lock_write(anon_vma);
}

void rust_helper_vma_prepare_anon_rmap_pre_update(struct vm_area_struct *vma)
{
	anon_rmap_tree_pre_update_vma(vma);
}

void rust_helper_vma_prepare_dcache_lock(struct address_space *mapping)
{
	flush_dcache_mmap_lock(mapping);
}

void rust_helper_vma_prepare_mapping_remove(struct vm_area_struct *vma,
					    struct address_space *mapping)
{
	mapping_rmap_tree_remove(vma, mapping);
}

void rust_helper_vma_prepare_mapping_insert(struct vm_area_struct *vma,
					    struct address_space *mapping)
{
	mapping_rmap_tree_insert(vma, mapping);
}

void rust_helper_vma_prepare_dcache_unlock(struct address_space *mapping)
{
	flush_dcache_mmap_unlock(mapping);
}

void rust_helper_vma_prepare_remove_shared(struct vm_area_struct *vma,
					   struct address_space *mapping)
{
	__remove_shared_vm_struct(vma, mapping);
}

void rust_helper_vma_prepare_iter_store(struct vma_iterator *vmi,
					struct vm_area_struct *vma)
{
	vma_iter_store_new(vmi, vma);
}

void rust_helper_vma_prepare_inc_map_count(struct mm_struct *mm)
{
	mm->map_count++;
}

void rust_helper_vma_prepare_anon_rmap_post_update(struct vm_area_struct *vma)
{
	anon_rmap_tree_post_update_vma(vma);
}

void rust_helper_vma_prepare_anon_unlock_write(struct anon_vma *anon_vma)
{
	anon_vma_unlock_write(anon_vma);
}

void rust_helper_vma_prepare_immap_unlock_write(struct address_space *mapping)
{
	i_mmap_unlock_write(mapping);
}

bool rust_helper_vma_prepare_skip_uprobe(struct vma_prepare *vp)
{
	return vp->skip_vma_uprobe;
}

void rust_helper_vma_prepare_uprobe_mmap(struct vm_area_struct *vma)
{
	uprobe_mmap(vma);
}

void rust_helper_vma_prepare_mark_detached(struct vm_area_struct *vma)
{
	vma_mark_detached(vma);
}

void rust_helper_vma_prepare_fput(struct file *file)
{
	fput(file);
}

void rust_helper_vma_prepare_unlink_anon(struct vm_area_struct *vma)
{
	unlink_anon_vmas(vma);
}

void rust_helper_vma_prepare_dec_map_count(struct mm_struct *mm)
{
	mm->map_count--;
}

void rust_helper_vma_prepare_policy_put(struct vm_area_struct *vma)
{
	mpol_put(vma_policy(vma));
}

void rust_helper_vma_prepare_warn_remove_end(struct vm_area_struct *vma,
					     struct vm_area_struct *remove)
{
	WARN_ON_ONCE(vma->vm_end < remove->vm_end);
}

void rust_helper_vma_prepare_free_vma(struct vm_area_struct *vma)
{
	vm_area_free(vma);
}

#endif /* CONFIG_RUST_VMA_PREPARE_COMPLETE */

/*
 * init_vma_prep() - Initializer wrapper for vma_prepare struct
 * @vp: The vma_prepare struct
 * @vma: The vma that will be altered once locked
 */
static void init_vma_prep(struct vma_prepare *vp, struct vm_area_struct *vma)
{
	init_multi_vma_prep(vp, vma, NULL);
}

#ifdef CONFIG_RUST_VMA_MERGE_COMPAT

struct vm_area_struct *
rust_helper_vma_merge_compat_vmg_prev(struct vma_merge_struct *vmg)
{
	return vmg->prev;
}

struct vm_area_struct *
rust_helper_vma_merge_compat_vmg_next(struct vma_merge_struct *vmg)
{
	return vmg->next;
}

struct vm_area_struct *
rust_helper_vma_merge_compat_vmg_middle(struct vma_merge_struct *vmg)
{
	return vmg->middle;
}

struct vm_area_struct *
rust_helper_vma_merge_compat_vmg_copied_from(struct vma_merge_struct *vmg)
{
	return vmg->copied_from;
}

bool rust_helper_vma_merge_compat_mempolicy_equal(struct vma_merge_struct *vmg,
						  struct vm_area_struct *vma)
{
	return mpol_equal(vmg->policy, vma_policy(vma));
}

bool rust_helper_vma_merge_compat_flags_compatible(struct vma_merge_struct *vmg,
						   struct vm_area_struct *vma)
{
	vma_flags_t diff = vma_flags_diff_pair(&vma->flags, &vmg->vma_flags);

	vma_flags_clear_mask(&diff, VMA_IGNORE_MERGE_FLAGS);
	return vma_flags_empty(&diff);
}

struct file *
rust_helper_vma_merge_compat_vmg_file(struct vma_merge_struct *vmg)
{
	return vmg->file;
}

struct file *
rust_helper_vma_merge_compat_vma_file(struct vm_area_struct *vma)
{
	return vma->vm_file;
}

bool rust_helper_vma_merge_compat_userfaultfd_compatible(struct vma_merge_struct *vmg,
							 struct vm_area_struct *vma)
{
	return is_mergeable_vm_userfaultfd_ctx(vma, vmg->uffd_ctx);
}

bool rust_helper_vma_merge_compat_anon_name_equal(struct vma_merge_struct *vmg,
						  struct vm_area_struct *vma)
{
	return anon_vma_name_eq(anon_vma_name(vma), vmg->anon_name);
}

bool rust_helper_vma_merge_compat_vma_has_anon_vma(struct vm_area_struct *vma)
{
	return vma && vma->anon_vma;
}

bool rust_helper_vma_merge_compat_anon_vma_chain_is_singular(struct vm_area_struct *vma)
{
	return list_is_singular(&vma->anon_vma_chain);
}

struct anon_vma *
rust_helper_vma_merge_compat_vmg_anon_vma(struct vma_merge_struct *vmg)
{
	return vmg->anon_vma;
}

struct anon_vma *
rust_helper_vma_merge_compat_vma_anon_vma(struct vm_area_struct *vma)
{
	return vma ? vma->anon_vma : NULL;
}

void
rust_helper_vma_merge_compat_validate_anon_vma(struct vma_merge_struct *vmg)
{
	struct vm_area_struct *src = vmg->middle;

	VM_WARN_ON(src && vmg->anon_vma != src->anon_vma);
}

bool
rust_helper_vma_merge_compat_vmg_is_cow_mapping(struct vma_merge_struct *vmg)
{
	return vma_flags_is_cow_mapping(&vmg->vma_flags);
}

unsigned long
rust_helper_vma_merge_compat_vmg_start(struct vma_merge_struct *vmg)
{
	return vmg->start;
}

unsigned long
rust_helper_vma_merge_compat_vmg_end(struct vma_merge_struct *vmg)
{
	return vmg->end;
}

unsigned long
rust_helper_vma_merge_compat_vmg_start_pgoff(struct vma_merge_struct *vmg)
{
	return vmg_start_pgoff(vmg);
}

unsigned long
rust_helper_vma_merge_compat_vmg_end_pgoff(struct vma_merge_struct *vmg)
{
	return vmg_end_pgoff(vmg);
}

unsigned long
rust_helper_vma_merge_compat_vmg_start_anon_pgoff(struct vma_merge_struct *vmg)
{
	return vmg_start_anon_pgoff(vmg);
}

unsigned long
rust_helper_vma_merge_compat_vmg_end_anon_pgoff(struct vma_merge_struct *vmg)
{
	return vmg_end_anon_pgoff(vmg);
}

unsigned long
rust_helper_vma_merge_compat_vma_start(struct vm_area_struct *vma)
{
	return vma->vm_start;
}

unsigned long
rust_helper_vma_merge_compat_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

unsigned long
rust_helper_vma_merge_compat_vma_start_pgoff(struct vm_area_struct *vma)
{
	return vma_start_pgoff(vma);
}

unsigned long
rust_helper_vma_merge_compat_vma_end_pgoff(struct vm_area_struct *vma)
{
	return vma_end_pgoff(vma);
}

unsigned long
rust_helper_vma_merge_compat_vma_start_anon_pgoff(struct vm_area_struct *vma)
{
	return vma_start_anon_pgoff(vma);
}

unsigned long
rust_helper_vma_merge_compat_vma_end_anon_pgoff(struct vm_area_struct *vma)
{
	return vma_end_anon_pgoff(vma);
}

static bool can_vma_merge_left(struct vma_merge_struct *vmg)
{
	return rust_vma_merge_compat_can_merge_left(vmg);
}

static bool can_vma_merge_right(struct vma_merge_struct *vmg,
				bool can_merge_left)
{
	return rust_vma_merge_compat_can_merge_right(vmg, can_merge_left);
}

#else

/*
 * Can the proposed VMA be merged with the left (previous) VMA taking into
 * account the start position of the proposed range.
 */
static bool can_vma_merge_left(struct vma_merge_struct *vmg)

{
	return vmg->prev && vmg->prev->vm_end == vmg->start &&
		can_vma_merge_after(vmg);
}

/*
 * Can the proposed VMA be merged with the right (next) VMA taking into
 * account the end position of the proposed range.
 *
 * In addition, if we can merge with the left VMA, ensure that left and right
 * anon_vma's are also compatible.
 */
static bool can_vma_merge_right(struct vma_merge_struct *vmg,
				bool can_merge_left)
{
	struct vm_area_struct *next = vmg->next;
	struct vm_area_struct *prev;

	if (!next || vmg->end != next->vm_start || !can_vma_merge_before(vmg))
		return false;

	if (!can_merge_left)
		return true;

	/*
	 * If we can merge with prev (left) and next (right), indicating that
	 * each VMA's anon_vma is compatible with the proposed anon_vma, this
	 * does not mean prev and next are compatible with EACH OTHER.
	 *
	 * We therefore check this in addition to mergeability to either side.
	 */
	prev = vmg->prev;
	return !prev->anon_vma || !next->anon_vma ||
		prev->anon_vma == next->anon_vma;
}

#endif /* CONFIG_RUST_VMA_MERGE_COMPAT */

/*
 * Close a vm structure and free it.
 */
#ifdef CONFIG_RUST_VMA_REGION_TEARDOWN

void remove_vma(struct vm_area_struct *vma)
{
	rust_vma_region_remove(vma);
}

#else

void remove_vma(struct vm_area_struct *vma)
{
	might_sleep();
	vma_close(vma);
	if (vma->vm_file)
		fput(vma->vm_file);
	mpol_put(vma_policy(vma));
	vm_area_free(vma);
}

#endif /* CONFIG_RUST_VMA_REGION_TEARDOWN */

/*
 * Get rid of page table information in the indicated region.
 *
 * Called with the mm semaphore held.
 */
#ifdef CONFIG_RUST_VMA_REGION_TEARDOWN

void unmap_region(struct unmap_desc *unmap)
{
	struct mmu_gather tlb;

	rust_vma_region_unmap(unmap, &tlb);
}

#else

void unmap_region(struct unmap_desc *unmap)
{
	struct mm_struct *mm = unmap->first->vm_mm;
	struct mmu_gather tlb;

	tlb_gather_mmu(&tlb, mm);
	update_hiwater_rss(mm);
	unmap_vmas(&tlb, unmap);
	mas_set(unmap->mas, unmap->tree_reset);
	free_pgtables(&tlb, unmap);
	tlb_finish_mmu(&tlb);
}

#endif /* CONFIG_RUST_VMA_REGION_TEARDOWN */

#ifdef CONFIG_RUST_VMA_REGION_TEARDOWN

void rust_helper_vma_region_might_sleep(void)
{
	might_sleep();
}

bool rust_helper_vma_region_needs_close(struct vm_area_struct *vma)
{
	return vma->vm_ops && vma->vm_ops->close;
}

void rust_helper_vma_region_close(struct vm_area_struct *vma)
{
	vma->vm_ops->close(vma);
	vma->vm_ops = &vma_dummy_vm_ops;
}

struct file *rust_helper_vma_region_file(struct vm_area_struct *vma)
{
	return vma->vm_file;
}

void rust_helper_vma_region_fput(struct file *file)
{
	fput(file);
}

void rust_helper_vma_region_policy_put(struct vm_area_struct *vma)
{
	mpol_put(vma_policy(vma));
}

void rust_helper_vma_region_free_vma(struct vm_area_struct *vma)
{
	vm_area_free(vma);
}

struct mm_struct *
rust_helper_vma_region_unmap_mm(struct unmap_desc *unmap)
{
	return unmap->first->vm_mm;
}

void rust_helper_vma_region_tlb_gather(struct mmu_gather *tlb,
				       struct mm_struct *mm)
{
	tlb_gather_mmu(tlb, mm);
}

void rust_helper_vma_region_update_hiwater(struct mm_struct *mm)
{
	update_hiwater_rss(mm);
}

void rust_helper_vma_region_unmap_vmas(struct mmu_gather *tlb,
				       struct unmap_desc *unmap)
{
	unmap_vmas(tlb, unmap);
}

void rust_helper_vma_region_iterator_reset(struct unmap_desc *unmap)
{
	mas_set(unmap->mas, unmap->tree_reset);
}

void rust_helper_vma_region_free_pgtables(struct mmu_gather *tlb,
					  struct unmap_desc *unmap)
{
	free_pgtables(tlb, unmap);
}

void rust_helper_vma_region_tlb_finish(struct mmu_gather *tlb)
{
	tlb_finish_mmu(tlb);
}

#endif /* CONFIG_RUST_VMA_REGION_TEARDOWN */

/*
 * __split_vma() bypasses sysctl_max_map_count checking.  We use this where it
 * has already been checked or doesn't make sense to fail.
 * VMA Iterator will point to the original VMA.
 */
#ifdef CONFIG_RUST_VMA_MODIFY_STATE

/* Rust directly defines __split_vma(). */

#elif defined(CONFIG_RUST_VMA_SPLIT)
__must_check int __split_vma(struct vma_iterator *vmi,
			     struct vm_area_struct *vma, unsigned long addr,
			     int new_below)
{
	return rust_vma_split(vmi, vma, addr, new_below, false);
}
#else
__must_check int __split_vma(struct vma_iterator *vmi,
			     struct vm_area_struct *vma, unsigned long addr,
			     int new_below)
{
	struct vma_prepare vp;
	struct vm_area_struct *new;
	int err;

	WARN_ON(vma->vm_start >= addr);
	WARN_ON(vma->vm_end <= addr);

	if (vma->vm_ops && vma->vm_ops->may_split) {
		err = vma->vm_ops->may_split(vma, addr);
		if (err)
			return err;
	}

	new = vm_area_dup(vma);
	if (!new)
		return -ENOMEM;

	if (new_below) {
		new->vm_end = addr;
	} else {
		new->vm_start = addr;
		vma_add_pgoff(new, linear_page_delta(vma, addr));
	}

	err = -ENOMEM;
	vma_iter_config(vmi, new->vm_start, new->vm_end);
	if (vma_iter_prealloc(vmi, new))
		goto out_free_vma;

	err = vma_dup_policy(vma, new);
	if (err)
		goto out_free_vmi;

	err = anon_vma_clone(new, vma, VMA_OP_SPLIT);
	if (err)
		goto out_free_mpol;

	if (new->vm_file)
		get_file(new->vm_file);

	if (new->vm_ops && new->vm_ops->open)
		new->vm_ops->open(new);

	vma_start_write(vma);
	vma_start_write(new);

	init_vma_prep(&vp, vma);
	vp.insert = new;
	vma_prepare(&vp);

	/*
	 * Get rid of huge pages and shared page tables straddling the split
	 * boundary.
	 */
	vma_adjust_trans_huge(vma, vma->vm_start, addr, NULL);
	if (is_vm_hugetlb_page(vma))
		hugetlb_split(vma, addr);

	if (new_below) {
		vma->vm_start = addr;
		vma_add_pgoff(vma, linear_page_delta(new, addr));
	} else {
		vma->vm_end = addr;
	}

	/* vma_complete stores the new vma */
	vma_complete(&vp, vmi, vma->vm_mm);
	validate_mm(vma->vm_mm);

	/* Success. */
	if (new_below)
		vma_next(vmi);
	else
		vma_prev(vmi);

	return 0;

out_free_mpol:
	mpol_put(vma_policy(new));
out_free_vmi:
	vma_iter_free(vmi);
out_free_vma:
	vm_area_free(new);
	return err;
}
#endif /* CONFIG_RUST_VMA_MODIFY_STATE */

/*
 * Split a vma into two pieces at address 'addr', a new vma is allocated
 * either for the first part or the tail.
 */
#ifdef CONFIG_RUST_VMA_MODIFY_STATE

/* Rust directly defines split_vma(). */

#elif defined(CONFIG_RUST_VMA_SPLIT)
int split_vma(struct vma_iterator *vmi, struct vm_area_struct *vma,
	      unsigned long addr, int new_below)
{
	return rust_vma_split(vmi, vma, addr, new_below, true);
}
#else
int split_vma(struct vma_iterator *vmi, struct vm_area_struct *vma,
	      unsigned long addr, int new_below)
{
	if (vma->vm_mm->map_count >= get_sysctl_max_map_count())
		return -ENOMEM;

	return __split_vma(vmi, vma, addr, new_below);
}
#endif /* CONFIG_RUST_VMA_MODIFY_STATE */

#ifdef CONFIG_RUST_VMA_SPLIT

int rust_helper_vma_split_map_count(struct vm_area_struct *vma)
{
	return vma->vm_mm->map_count;
}

int rust_helper_vma_split_max_map_count(void)
{
	return get_sysctl_max_map_count();
}

void rust_helper_vma_split_warn_on_invalid(struct vm_area_struct *vma,
					   unsigned long addr)
{
	WARN_ON(vma->vm_start >= addr);
	WARN_ON(vma->vm_end <= addr);
}

bool rust_helper_vma_split_has_may_split(struct vm_area_struct *vma)
{
	return vma->vm_ops && vma->vm_ops->may_split;
}

int rust_helper_vma_split_may_split(struct vm_area_struct *vma,
				    unsigned long addr)
{
	return vma->vm_ops->may_split(vma, addr);
}

struct vm_area_struct *
rust_helper_vma_split_dup(struct vm_area_struct *vma)
{
	return vm_area_dup(vma);
}

void rust_helper_vma_split_free(struct vm_area_struct *vma)
{
	vm_area_free(vma);
}

unsigned long rust_helper_vma_split_vma_start(struct vm_area_struct *vma)
{
	return vma->vm_start;
}

unsigned long rust_helper_vma_split_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

void rust_helper_vma_split_set_start(struct vm_area_struct *vma,
				     unsigned long start)
{
	vma->vm_start = start;
}

void rust_helper_vma_split_set_end(struct vm_area_struct *vma,
				   unsigned long end)
{
	vma->vm_end = end;
}

void rust_helper_vma_split_add_pgoff(struct vm_area_struct *target,
				     struct vm_area_struct *source,
				     unsigned long addr)
{
	vma_add_pgoff(target, linear_page_delta(source, addr));
}

void rust_helper_vma_split_iter_config(struct vma_iterator *vmi,
				       unsigned long start, unsigned long end)
{
	vma_iter_config(vmi, start, end);
}

int rust_helper_vma_split_iter_prealloc(struct vma_iterator *vmi,
					struct vm_area_struct *vma)
{
	return vma_iter_prealloc(vmi, vma);
}

void rust_helper_vma_split_iter_free(struct vma_iterator *vmi)
{
	vma_iter_free(vmi);
}

int rust_helper_vma_split_dup_policy(struct vm_area_struct *src,
				     struct vm_area_struct *dst)
{
	return vma_dup_policy(src, dst);
}

int rust_helper_vma_split_anon_clone(struct vm_area_struct *dst,
				     struct vm_area_struct *src)
{
	return anon_vma_clone(dst, src, VMA_OP_SPLIT);
}

void rust_helper_vma_split_policy_put(struct vm_area_struct *vma)
{
	mpol_put(vma_policy(vma));
}

bool rust_helper_vma_split_has_file(struct vm_area_struct *vma)
{
	return vma->vm_file;
}

void rust_helper_vma_split_get_file(struct vm_area_struct *vma)
{
	get_file(vma->vm_file);
}

bool rust_helper_vma_split_has_open(struct vm_area_struct *vma)
{
	return vma->vm_ops && vma->vm_ops->open;
}

void rust_helper_vma_split_open(struct vm_area_struct *vma)
{
	vma->vm_ops->open(vma);
}

void rust_helper_vma_split_start_write(struct vm_area_struct *vma)
{
	vma_start_write(vma);
}

void rust_helper_vma_split_init_prepare(struct vma_prepare *vp,
					struct vm_area_struct *vma,
					struct vm_area_struct *insert)
{
	init_vma_prep(vp, vma);
	vp->insert = insert;
}

void rust_helper_vma_split_prepare(struct vma_prepare *vp)
{
	vma_prepare(vp);
}

void rust_helper_vma_split_adjust_trans_huge(struct vm_area_struct *vma,
					     unsigned long addr)
{
	vma_adjust_trans_huge(vma, vma->vm_start, addr, NULL);
}

bool rust_helper_vma_split_is_hugetlb(struct vm_area_struct *vma)
{
	return is_vm_hugetlb_page(vma);
}

void rust_helper_vma_split_hugetlb(struct vm_area_struct *vma,
				   unsigned long addr)
{
	hugetlb_split(vma, addr);
}

void rust_helper_vma_split_complete(struct vma_prepare *vp,
				    struct vma_iterator *vmi,
				    struct vm_area_struct *vma)
{
	vma_complete(vp, vmi, vma->vm_mm);
}

void rust_helper_vma_split_validate_mm(struct vm_area_struct *vma)
{
	validate_mm(vma->vm_mm);
}

void rust_helper_vma_split_next(struct vma_iterator *vmi)
{
	vma_next(vmi);
}

void rust_helper_vma_split_prev(struct vma_iterator *vmi)
{
	vma_prev(vmi);
}

#endif /* CONFIG_RUST_VMA_SPLIT */

/*
 * dup_anon_vma() - Helper function to duplicate anon_vma on VMA merge in the
 * instance that the destination VMA has no anon_vma but the source does.
 *
 * @dst: The destination VMA
 * @src: The source VMA
 * @dup: Pointer to the destination VMA when successful.
 *
 * Returns: 0 on success.
 */
static int dup_anon_vma(struct vm_area_struct *dst,
			struct vm_area_struct *src, struct vm_area_struct **dup)
{
	/*
	 * There are three cases to consider for correctly propagating
	 * anon_vma's on merge.
	 *
	 * The first is trivial - neither VMA has anon_vma, we need not do
	 * anything.
	 *
	 * The second where both have anon_vma is also a no-op, as they must
	 * then be the same, so there is simply nothing to copy.
	 *
	 * Here we cover the third - if the destination VMA has no anon_vma,
	 * that is it is unfaulted, we need to ensure that the newly merged
	 * range is referenced by the anon_vma's of the source.
	 */
	if (src->anon_vma && !dst->anon_vma) {
		int ret;

		vma_assert_write_locked(dst);
		dst->anon_vma = src->anon_vma;
		ret = anon_vma_clone(dst, src, VMA_OP_MERGE_UNFAULTED);
		if (ret)
			return ret;

		*dup = dst;
	}

	return 0;
}

#ifdef CONFIG_DEBUG_VM_MAPLE_TREE
void validate_mm(struct mm_struct *mm)
{
	int bug = 0;
	int i = 0;
	struct vm_area_struct *vma;
	VMA_ITERATOR(vmi, mm, 0);

	mt_validate(&mm->mm_mt);
	for_each_vma(vmi, vma) {
#ifdef CONFIG_DEBUG_VM_RB
		struct anon_vma *anon_vma = vma->anon_vma;
		struct anon_vma_chain *avc;
#endif
		unsigned long vmi_start, vmi_end;
		bool warn = 0;

		vmi_start = vma_iter_addr(&vmi);
		vmi_end = vma_iter_end(&vmi);
		if (VM_WARN_ON_ONCE_MM(vma->vm_end != vmi_end, mm))
			warn = 1;

		if (VM_WARN_ON_ONCE_MM(vma->vm_start != vmi_start, mm))
			warn = 1;

		if (warn) {
			pr_emerg("issue in %s\n", current->comm);
			dump_stack();
			dump_vma(vma);
			pr_emerg("tree range: %px start %lx end %lx\n", vma,
				 vmi_start, vmi_end - 1);
			vma_iter_dump_tree(&vmi);
		}

#ifdef CONFIG_DEBUG_VM_RB
		if (anon_vma) {
			anon_vma_lock_read(anon_vma);
			list_for_each_entry(avc, &vma->anon_vma_chain, same_vma)
				anon_rmap_tree_verify(avc);
			anon_vma_unlock_read(anon_vma);
		}
#endif
		/* Check for a infinite loop */
		if (++i > mm->map_count + 10) {
			i = -1;
			break;
		}
	}
	if (i != mm->map_count) {
		pr_emerg("map_count %d vma iterator %d\n", mm->map_count, i);
		bug = 1;
	}
	VM_BUG_ON_MM(bug, mm);
}
#endif /* CONFIG_DEBUG_VM_MAPLE_TREE */

/*
 * Based on the vmg flag indicating whether we need to adjust the vm_start field
 * for the middle or next VMA, we calculate what the range of the newly adjusted
 * VMA ought to be, and set the VMA's range accordingly.
 */
static void vmg_adjust_set_range(struct vma_merge_struct *vmg)
{
	if (vmg->__adjust_middle_start) {
		/*
		 * vmg->start    vmg->end
		 * |             |
		 * v    merge    v
		 * <------------->
		 *         delta
		 *        <------>
		 * |------|----------------|
		 * | prev |    middle      |
		 * |------|----------------|
		 *        ^
		 *        |
		 *        middle->vm_start
		 */
		struct vm_area_struct *middle = vmg->middle;
		const unsigned long delta = vmg->end - middle->vm_start;

		__vma_set_range(middle, vmg->end, middle->vm_end);
		vma_add_pgoff(middle, delta >> PAGE_SHIFT);
	} else if (vmg->__adjust_next_start) {
		/*
		 *                Originally:
		 *
		 *            vmg->start   vmg->end
		 *            |            |
		 *            v    merge   v
		 *            <------------>
		 *            .            .
		 * merge_existing_range() updates to:
		 *            .            .
		 * vmg->start vmg->end     .
		 * |          |            .
		 * v  retain  v            .
		 * <---------->            .
		 *             delta       .
		 *            <----->      .
		 * |----------------|------|
		 * |    middle      | next |
		 * |----------------|------|
		 *                  ^
		 *                  |
		 *                  next->vm_start
		 */
		struct vm_area_struct *next = vmg->next;
		const unsigned long delta = next->vm_start - vmg->end;

		__vma_set_range(next, vmg->end, next->vm_end);
		vma_sub_pgoff(next, delta >> PAGE_SHIFT);
	}
}

/*
 * Actually perform the VMA merge operation.
 *
 * IMPORTANT: We guarantee that, should vmg->give_up_on_oom is set, to not
 * modify any VMAs or cause inconsistent state should an OOM condition arise.
 *
 * Returns 0 on success, or an error value on failure.
 */
#ifdef CONFIG_RUST_VMA_MODIFY_STATE

/* Rust directly defines commit_merge(). */

#elif defined(CONFIG_RUST_VMA_MERGE_COMMIT)

int commit_merge(struct vma_merge_struct *vmg)
{
	return rust_vma_merge_commit(vmg);
}

#else

int commit_merge(struct vma_merge_struct *vmg)
{
	struct vm_area_struct *vma;
	struct vma_prepare vp;

	if (vmg->__adjust_next_start) {
		/* We manipulate middle and adjust next, which is the target. */
		vma = vmg->middle;
		vma_iter_config(vmg->vmi, vmg->end, vmg->next->vm_end);
	} else {
		vma = vmg->target;
		 /* Note: vma iterator must be pointing to 'start'. */
		vma_iter_config(vmg->vmi, vmg->start, vmg->end);
	}

	init_multi_vma_prep(&vp, vma, vmg);

	/*
	 * If vmg->give_up_on_oom is set, we're safe, because we don't actually
	 * manipulate any VMAs until we succeed at preallocation.
	 *
	 * Past this point, we will not return an error.
	 */
	if (vma_iter_prealloc(vmg->vmi, vma))
		return -ENOMEM;

	vma_prepare(&vp);
	/*
	 * THP pages may need to do additional splits if we increase
	 * middle->vm_start.
	 */
	vma_adjust_trans_huge(vma, vmg->start, vmg->end,
			      vmg->__adjust_middle_start ? vmg->middle : NULL);
	vma_set_range(vma, vmg->start, vmg->end, vmg_start_pgoff(vmg),
		      vmg_start_anon_pgoff(vmg));
	vmg_adjust_set_range(vmg);
	vma_iter_store_overwrite(vmg->vmi, vmg->target);

	vma_complete(&vp, vmg->vmi, vma->vm_mm);

	return 0;
}

#endif /* CONFIG_RUST_VMA_MODIFY_STATE */

#ifdef CONFIG_RUST_VMA_MERGE_COMMIT

bool rust_helper_vma_merge_commit_adjust_next_start(struct vma_merge_struct *vmg)
{
	return vmg->__adjust_next_start;
}

struct vm_area_struct *
rust_helper_vma_merge_commit_middle(struct vma_merge_struct *vmg)
{
	return vmg->middle;
}

struct vm_area_struct *
rust_helper_vma_merge_commit_target(struct vma_merge_struct *vmg)
{
	return vmg->target;
}

void rust_helper_vma_merge_commit_config_next(struct vma_merge_struct *vmg)
{
	vma_iter_config(vmg->vmi, vmg->end, vmg->next->vm_end);
}

void rust_helper_vma_merge_commit_config_range(struct vma_merge_struct *vmg)
{
	vma_iter_config(vmg->vmi, vmg->start, vmg->end);
}

void rust_helper_vma_merge_commit_init_prepare(struct vma_prepare *vp,
					       struct vm_area_struct *vma,
					       struct vma_merge_struct *vmg)
{
	init_multi_vma_prep(vp, vma, vmg);
}

int rust_helper_vma_merge_commit_prealloc(struct vma_merge_struct *vmg,
					  struct vm_area_struct *vma)
{
	return vma_iter_prealloc(vmg->vmi, vma);
}

void rust_helper_vma_merge_commit_prepare(struct vma_prepare *vp)
{
	vma_prepare(vp);
}

void rust_helper_vma_merge_commit_adjust_huge(struct vma_merge_struct *vmg,
					      struct vm_area_struct *vma)
{
	vma_adjust_trans_huge(vma, vmg->start, vmg->end,
			      vmg->__adjust_middle_start ? vmg->middle : NULL);
}

void rust_helper_vma_merge_commit_set_range(struct vma_merge_struct *vmg,
					    struct vm_area_struct *vma)
{
	vma_set_range(vma, vmg->start, vmg->end, vmg_start_pgoff(vmg),
		      vmg_start_anon_pgoff(vmg));
}

void rust_helper_vma_merge_commit_adjust_set_range(struct vma_merge_struct *vmg)
{
	vmg_adjust_set_range(vmg);
}

void rust_helper_vma_merge_commit_store(struct vma_merge_struct *vmg)
{
	vma_iter_store_overwrite(vmg->vmi, vmg->target);
}

void rust_helper_vma_merge_commit_complete(struct vma_prepare *vp,
					   struct vma_merge_struct *vmg,
					   struct vm_area_struct *vma)
{
	vma_complete(vp, vmg->vmi, vma->vm_mm);
}

#endif /* CONFIG_RUST_VMA_MERGE_COMMIT */

/* We can only remove VMAs when merging if they do not have a close hook. */
static bool can_merge_remove_vma(struct vm_area_struct *vma)
{
	return !vma->vm_ops || !vma->vm_ops->close;
}

/*
 * vma_merge_existing_range - Attempt to merge VMAs based on a VMA having its
 * attributes modified.
 *
 * @vmg: Describes the modifications being made to a VMA and associated
 *       metadata.
 *
 * When the attributes of a range within a VMA change, then it might be possible
 * for immediately adjacent VMAs to be merged into that VMA due to having
 * identical properties.
 *
 * This function checks for the existence of any such mergeable VMAs and updates
 * the maple tree describing the @vmg->middle->vm_mm address space to account
 * for this, as well as any VMAs shrunk/expanded/deleted as a result of this
 * merge.
 *
 * As part of this operation, if a merge occurs, the @vmg object will have its
 * vma, start, end, and pgoff fields modified to execute the merge. Subsequent
 * calls to this function should reset these fields.
 *
 * Returns: The merged VMA if merge succeeds, or NULL otherwise.
 *
 * ASSUMPTIONS:
 * - The caller must assign the VMA to be modified to @vmg->middle.
 * - The caller must have set @vmg->prev to the previous VMA, if there is one.
 * - The caller must not set @vmg->next, as we determine this.
 * - The caller must hold a WRITE lock on the mm_struct->mmap_lock.
 * - vmi must be positioned within [@vmg->middle->vm_start, @vmg->middle->vm_end).
 */
#ifdef CONFIG_RUST_VMA_MERGE_EXISTING

static __must_check struct vm_area_struct *
vma_merge_existing_range(struct vma_merge_struct *vmg)
{
	struct rust_vme_state state = {
		.vmg = vmg,
		.sticky_flags = vma_flags_and_mask(&vmg->vma_flags,
						   VMA_STICKY_FLAGS),
	};

	return rust_vma_merge_existing(&state);
}

#else

static __must_check struct vm_area_struct *vma_merge_existing_range(
		struct vma_merge_struct *vmg)
{
	vma_flags_t sticky_flags = vma_flags_and_mask(&vmg->vma_flags,
						      VMA_STICKY_FLAGS);
	struct vm_area_struct *middle = vmg->middle;
	struct vm_area_struct *prev = vmg->prev;
	struct vm_area_struct *next;
	struct vm_area_struct *anon_dup = NULL;
	unsigned long start = vmg->start;
	unsigned long end = vmg->end;
	bool left_side = middle && start == middle->vm_start;
	bool right_side = middle && end == middle->vm_end;
	int err = 0;
	bool merge_left, merge_right, merge_both;

	mmap_assert_write_locked(vmg->mm);
	VM_WARN_ON_VMG(!middle, vmg); /* We are modifying a VMA, so caller must specify. */
	VM_WARN_ON_VMG(vmg->next, vmg); /* We set this. */
	VM_WARN_ON_VMG(prev && start <= prev->vm_start, vmg);
	VM_WARN_ON_VMG(start >= end, vmg);

	/*
	 * If middle == prev, then we are offset into a VMA. Otherwise, if we are
	 * not, we must span a portion of the VMA.
	 */
	VM_WARN_ON_VMG(middle &&
		       ((middle != prev && vmg->start != middle->vm_start) ||
			vmg->end > middle->vm_end), vmg);
	/* The vmi must be positioned within vmg->middle. */
	VM_WARN_ON_VMG(middle &&
		       !(vma_iter_addr(vmg->vmi) >= middle->vm_start &&
			 vma_iter_addr(vmg->vmi) < middle->vm_end), vmg);
	/* An existing merge can never be used by the mremap() logic. */
	VM_WARN_ON_VMG(vmg->copied_from, vmg);

	vmg->state = VMA_MERGE_NOMERGE;

	/*
	 * If a special mapping or if the range being modified is neither at the
	 * furthermost left or right side of the VMA, then we have no chance of
	 * merging and should abort.
	 */
	if (vma_flags_test_any_mask(&vmg->vma_flags, VMA_SPECIAL_FLAGS) ||
	    (!left_side && !right_side))
		return NULL;

	if (left_side)
		merge_left = can_vma_merge_left(vmg);
	else
		merge_left = false;

	if (right_side) {
		next = vmg->next = vma_iter_next_range(vmg->vmi);
		vma_iter_prev_range(vmg->vmi);

		merge_right = can_vma_merge_right(vmg, merge_left);
	} else {
		merge_right = false;
		next = NULL;
	}

	if (merge_left)		/* If merging prev, position iterator there. */
		vma_prev(vmg->vmi);
	else if (!merge_right)	/* If we have nothing to merge, abort. */
		return NULL;

	merge_both = merge_left && merge_right;
	/* If we span the entire VMA, a merge implies it will be deleted. */
	vmg->__remove_middle = left_side && right_side;

	/*
	 * If we need to remove middle in its entirety but are unable to do so,
	 * we have no sensible recourse but to abort the merge.
	 */
	if (vmg->__remove_middle && !can_merge_remove_vma(middle))
		return NULL;

	/*
	 * If we merge both VMAs, then next is also deleted. This implies
	 * merge_will_delete_vma also.
	 */
	vmg->__remove_next = merge_both;

	/*
	 * If we cannot delete next, then we can reduce the operation to merging
	 * prev and middle (thereby deleting middle).
	 */
	if (vmg->__remove_next && !can_merge_remove_vma(next)) {
		vmg->__remove_next = false;
		merge_right = false;
		merge_both = false;
	}

	/* No matter what happens, we will be adjusting middle. */
	vma_start_write(middle);

	if (merge_right) {
		vma_flags_t next_sticky;

		vma_start_write(next);
		vmg->target = next;
		next_sticky = vma_flags_and_mask(&next->flags, VMA_STICKY_FLAGS);
		vma_flags_set_mask(&sticky_flags, next_sticky);
	}

	if (merge_left) {
		vma_flags_t prev_sticky;

		vma_start_write(prev);
		vmg->target = prev;

		prev_sticky = vma_flags_and_mask(&prev->flags, VMA_STICKY_FLAGS);
		vma_flags_set_mask(&sticky_flags, prev_sticky);
	}

	if (merge_both) {
		/*
		 * |<-------------------->|
		 * |-------********-------|
		 *   prev   middle   next
		 *  extend  delete  delete
		 */
		vmg->start = prev->vm_start;
		vmg->end = next->vm_end;
		vmg->pgoff = vma_start_pgoff(prev);
		vmg->anon_pgoff = vma_start_anon_pgoff(prev);

		/*
		 * We already ensured anon_vma compatibility above, so now it's
		 * simply a case of, if prev has no anon_vma object, which of
		 * next or middle contains the anon_vma we must duplicate.
		 */
		err = dup_anon_vma(prev, next->anon_vma ? next : middle,
				   &anon_dup);
	} else if (merge_left) {
		/*
		 * |<------------>|      OR
		 * |<----------------->|
		 * |-------*************
		 *   prev     middle
		 *  extend shrink/delete
		 */
		vmg->start = prev->vm_start;
		vmg->pgoff = vma_start_pgoff(prev);
		vmg->anon_pgoff = vma_start_anon_pgoff(prev);

		if (!vmg->__remove_middle)
			vmg->__adjust_middle_start = true;

		err = dup_anon_vma(prev, middle, &anon_dup);
	} else { /* merge_right */
		/*
		 *     |<------------->| OR
		 * |<----------------->|
		 * *************-------|
		 *    middle     next
		 * shrink/delete extend
		 */
		const pgoff_t pglen = vmg_pages(vmg);

		VM_WARN_ON_VMG(!merge_right, vmg);
		/* If we are offset into a VMA, then prev must be middle. */
		VM_WARN_ON_VMG(vmg->start > middle->vm_start && prev && middle != prev, vmg);

		if (vmg->__remove_middle) {
			vmg->end = next->vm_end;
			vmg->pgoff = vma_start_pgoff(next) - pglen;
			vmg->anon_pgoff = vma_start_anon_pgoff(next) - pglen;
		} else {
			/* We shrink middle and expand next. */
			vmg->__adjust_next_start = true;
			vmg->start = middle->vm_start;
			vmg->end = start;
			vmg->pgoff = vma_start_pgoff(middle);
			vmg->anon_pgoff = vma_start_anon_pgoff(middle);
		}

		err = dup_anon_vma(next, middle, &anon_dup);
	}

	if (err || commit_merge(vmg))
		goto abort;

	vma_set_flags_mask(vmg->target, sticky_flags);
	khugepaged_enter_vma(vmg->target, vmg->vm_flags);
	vmg->state = VMA_MERGE_SUCCESS;
	return vmg->target;

abort:
	vma_iter_set(vmg->vmi, start);
	vma_iter_load(vmg->vmi);

	if (anon_dup)
		unlink_anon_vmas(anon_dup);

	/*
	 * This means we have failed to clone anon_vma's correctly, but no
	 * actual changes to VMAs have occurred, so no harm no foul - if the
	 * user doesn't want this reported and instead just wants to give up on
	 * the merge, allow it.
	 */
	if (!vmg->give_up_on_oom)
		vmg->state = VMA_MERGE_ERROR_NOMEM;
	return NULL;
}

#endif /* CONFIG_RUST_VMA_MERGE_EXISTING */

#ifdef CONFIG_RUST_VMA_MERGE_EXISTING

void rust_helper_vma_merge_existing_validate(struct rust_vme_state *state)
{
	struct vma_merge_struct *vmg = state->vmg;
	struct vm_area_struct *middle = vmg->middle;
	unsigned long start = vmg->start;
	unsigned long end = vmg->end;

	mmap_assert_write_locked(vmg->mm);
	VM_WARN_ON_VMG(!middle, vmg);
	VM_WARN_ON_VMG(vmg->next, vmg);
	VM_WARN_ON_VMG(vmg->prev && start <= vmg->prev->vm_start, vmg);
	VM_WARN_ON_VMG(start >= end, vmg);
	VM_WARN_ON_VMG(middle &&
		       ((middle != vmg->prev && start != middle->vm_start) ||
			end > middle->vm_end), vmg);
	VM_WARN_ON_VMG(middle &&
		       !(vma_iter_addr(vmg->vmi) >= middle->vm_start &&
			 vma_iter_addr(vmg->vmi) < middle->vm_end), vmg);
	VM_WARN_ON_VMG(vmg->copied_from, vmg);
}

void rust_helper_vma_merge_existing_set_nomerge(struct rust_vme_state *state)
{
	state->vmg->state = VMA_MERGE_NOMERGE;
}

void rust_helper_vma_merge_existing_set_success(struct rust_vme_state *state)
{
	state->vmg->state = VMA_MERGE_SUCCESS;
}

void rust_helper_vma_merge_existing_set_nomem(struct rust_vme_state *state)
{
	state->vmg->state = VMA_MERGE_ERROR_NOMEM;
}

bool rust_helper_vma_merge_existing_is_special(struct rust_vme_state *state)
{
	return vma_flags_test_any_mask(&state->vmg->vma_flags,
				       VMA_SPECIAL_FLAGS);
}

bool rust_helper_vma_merge_existing_can_merge_left(struct rust_vme_state *state)
{
	return can_vma_merge_left(state->vmg);
}

bool rust_helper_vma_merge_existing_can_merge_right(struct rust_vme_state *state,
						    bool can_merge_left)
{
	return can_vma_merge_right(state->vmg, can_merge_left);
}

bool rust_helper_vma_merge_existing_give_up_on_oom(struct rust_vme_state *state)
{
	return state->vmg->give_up_on_oom;
}

struct vm_area_struct *
rust_helper_vma_merge_existing_middle(struct rust_vme_state *state)
{
	return state->vmg->middle;
}

struct vm_area_struct *
rust_helper_vma_merge_existing_prev(struct rust_vme_state *state)
{
	return state->vmg->prev;
}

unsigned long
rust_helper_vma_merge_existing_start(struct rust_vme_state *state)
{
	return state->vmg->start;
}

unsigned long
rust_helper_vma_merge_existing_end(struct rust_vme_state *state)
{
	return state->vmg->end;
}

unsigned long rust_helper_vma_merge_existing_vma_start(struct vm_area_struct *vma)
{
	return vma->vm_start;
}

unsigned long rust_helper_vma_merge_existing_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

unsigned long rust_helper_vma_merge_existing_vma_start_pgoff(struct vm_area_struct *vma)
{
	return vma_start_pgoff(vma);
}

unsigned long rust_helper_vma_merge_existing_vma_start_anon_pgoff(struct vm_area_struct *vma)
{
	return vma_start_anon_pgoff(vma);
}

unsigned long rust_helper_vma_merge_existing_pages(struct rust_vme_state *state)
{
	return vmg_pages(state->vmg);
}

struct vm_area_struct *
rust_helper_vma_merge_existing_iter_next_range(struct rust_vme_state *state)
{
	return vma_iter_next_range(state->vmg->vmi);
}

void rust_helper_vma_merge_existing_iter_prev_range(struct rust_vme_state *state)
{
	vma_iter_prev_range(state->vmg->vmi);
}

void rust_helper_vma_merge_existing_iter_set(struct rust_vme_state *state, unsigned long start)
{
	vma_iter_set(state->vmg->vmi, start);
}

void rust_helper_vma_merge_existing_iter_load(struct rust_vme_state *state)
{
	vma_iter_load(state->vmg->vmi);
}

void rust_helper_vma_merge_existing_set_next(struct rust_vme_state *state,
					     struct vm_area_struct *next)
{
	state->vmg->next = next;
}

void rust_helper_vma_merge_existing_prev_range(struct rust_vme_state *state)
{
	vma_prev(state->vmg->vmi);
}

bool rust_helper_vma_merge_existing_can_remove(struct vm_area_struct *vma)
{
	return can_merge_remove_vma(vma);
}

void rust_helper_vma_merge_existing_start_write(struct vm_area_struct *vma)
{
	vma_start_write(vma);
}

void rust_helper_vma_merge_existing_add_target_sticky(struct rust_vme_state *state,
						      struct vm_area_struct *vma)
{
	vma_flags_t sticky_flags =
		vma_flags_and_mask(&vma->flags, VMA_STICKY_FLAGS);

	vma_flags_set_mask(&state->sticky_flags, sticky_flags);
}

void rust_helper_vma_merge_existing_apply_sticky(struct rust_vme_state *state,
						 struct vm_area_struct *vma)
{
	vma_set_flags_mask(vma, state->sticky_flags);
}

void rust_helper_vma_merge_existing_set_remove_middle(struct rust_vme_state *state, bool remove)
{
	state->vmg->__remove_middle = remove;
}

void rust_helper_vma_merge_existing_set_remove_next(struct rust_vme_state *state, bool remove)
{
	state->vmg->__remove_next = remove;
}

void rust_helper_vma_merge_existing_set_adjust_middle_start(struct rust_vme_state *state,
							    bool adjust)
{
	state->vmg->__adjust_middle_start = adjust;
}

void rust_helper_vma_merge_existing_set_adjust_next_start(struct rust_vme_state *state,
							  bool adjust)
{
	state->vmg->__adjust_next_start = adjust;
}

void rust_helper_vma_merge_existing_set_target(struct rust_vme_state *state,
					       struct vm_area_struct *target)
{
	state->vmg->target = target;
}

void rust_helper_vma_merge_existing_set_start(struct rust_vme_state *state, unsigned long start)
{
	state->vmg->start = start;
}

void rust_helper_vma_merge_existing_set_end(struct rust_vme_state *state, unsigned long end)
{
	state->vmg->end = end;
}

void rust_helper_vma_merge_existing_set_start_pgoffs(struct rust_vme_state *state,
						     struct vm_area_struct *vma)
{
	state->vmg->pgoff = vma_start_pgoff(vma);
	state->vmg->anon_pgoff = vma_start_anon_pgoff(vma);
}

void rust_helper_vma_merge_existing_set_pgoffs(struct rust_vme_state *state, unsigned long pgoff,
					       unsigned long anon_pgoff)
{
	state->vmg->pgoff = pgoff;
	state->vmg->anon_pgoff = anon_pgoff;
}

bool rust_helper_vma_merge_existing_vma_has_anon_vma(struct vm_area_struct *vma)
{
	return vma->anon_vma;
}

int rust_helper_vma_merge_existing_dup_anon(struct rust_vme_state *state,
					    struct vm_area_struct *dst,
					    struct vm_area_struct *src)
{
	return dup_anon_vma(dst, src, &state->anon_dup);
}

void rust_helper_vma_merge_existing_unlink_anon(struct rust_vme_state *state)
{
	if (state->anon_dup)
		unlink_anon_vmas(state->anon_dup);
}

int rust_helper_vma_merge_existing_commit(struct rust_vme_state *state)
{
	return commit_merge(state->vmg);
}

void rust_helper_vma_merge_existing_khugepaged_enter(struct rust_vme_state *state,
						     struct vm_area_struct *target)
{
	khugepaged_enter_vma(target, state->vmg->vm_flags);
}

void rust_helper_vma_merge_existing_debug_right(struct rust_vme_state *state, bool merge_right)
{
	struct vma_merge_struct *vmg = state->vmg;
	struct vm_area_struct *middle = vmg->middle;

	VM_WARN_ON_VMG(!merge_right, vmg);
	VM_WARN_ON_VMG(vmg->start > middle->vm_start &&
		       vmg->prev && middle != vmg->prev, vmg);
}

#endif /* CONFIG_RUST_VMA_MERGE_EXISTING */

/*
 * vma_merge_new_range - Attempt to merge a new VMA into address space
 *
 * @vmg: Describes the VMA we are adding, in the range @vmg->start to @vmg->end
 *       (exclusive), which we try to merge with any adjacent VMAs if possible.
 *
 * We are about to add a VMA to the address space starting at @vmg->start and
 * ending at @vmg->end. There are three different possible scenarios:
 *
 * 1. There is a VMA with identical properties immediately adjacent to the
 *    proposed new VMA [@vmg->start, @vmg->end) either before or after it -
 *    EXPAND that VMA:
 *
 * Proposed:       |-----|  or  |-----|
 * Existing:  |----|                  |----|
 *
 * 2. There are VMAs with identical properties immediately adjacent to the
 *    proposed new VMA [@vmg->start, @vmg->end) both before AND after it -
 *    EXPAND the former and REMOVE the latter:
 *
 * Proposed:       |-----|
 * Existing:  |----|     |----|
 *
 * 3. There are no VMAs immediately adjacent to the proposed new VMA or those
 *    VMAs do not have identical attributes - NO MERGE POSSIBLE.
 *
 * In instances where we can merge, this function returns the expanded VMA which
 * will have its range adjusted accordingly and the underlying maple tree also
 * adjusted.
 *
 * Returns: In instances where no merge was possible, NULL. Otherwise, a pointer
 *          to the VMA we expanded.
 *
 * This function adjusts @vmg to provide @vmg->next if not already specified,
 * and adjusts [@vmg->start, @vmg->end) to span the expanded range.
 *
 * ASSUMPTIONS:
 * - The caller must hold a WRITE lock on the mm_struct->mmap_lock.
 * - The caller must have determined that [@vmg->start, @vmg->end) is empty,
     other than VMAs that will be unmapped should the operation succeed.
 * - The caller must have specified the previous vma in @vmg->prev.
 * - The caller must have specified the next vma in @vmg->next.
 * - The caller must have positioned the vmi at or before the gap.
 */
#ifdef CONFIG_RUST_VMA_MERGE_NEW_RANGE

struct vm_area_struct *vma_merge_new_range(struct vma_merge_struct *vmg)
{
	struct rust_vma_merge_new_range_state state = {
		.vmg = vmg,
		.prev = vmg->prev,
		.next = vmg->next,
		.end = vmg->end,
		.just_expand = vmg->just_expand,
	};

	return rust_vma_merge_new_range(&state);
}

#else

struct vm_area_struct *vma_merge_new_range(struct vma_merge_struct *vmg)
{
	struct vm_area_struct *prev = vmg->prev;
	struct vm_area_struct *next = vmg->next;
	unsigned long end = vmg->end;
	bool can_merge_left, can_merge_right;

	mmap_assert_write_locked(vmg->mm);
	VM_WARN_ON_VMG(vmg->middle, vmg);
	VM_WARN_ON_VMG(vmg->target, vmg);
	/* vmi must point at or before the gap. */
	VM_WARN_ON_VMG(vma_iter_addr(vmg->vmi) > end, vmg);

	vmg->state = VMA_MERGE_NOMERGE;

	/* Special VMAs are unmergeable, also if no prev/next. */
	if (vma_flags_test_any_mask(&vmg->vma_flags, VMA_SPECIAL_FLAGS) ||
	    (!prev && !next))
		return NULL;

	can_merge_left = can_vma_merge_left(vmg);
	can_merge_right = !vmg->just_expand && can_vma_merge_right(vmg, can_merge_left);

	/* If we can merge with the next VMA, adjust vmg accordingly. */
	if (can_merge_right) {
		vmg->end = next->vm_end;
		vmg->target = next;
	}

	/* If we can merge with the previous VMA, adjust vmg accordingly. */
	if (can_merge_left) {
		vmg->start = prev->vm_start;
		vmg->target = prev;
		vmg->pgoff = vma_start_pgoff(prev);
		vmg->anon_pgoff = vma_start_anon_pgoff(prev);

		/*
		 * If this merge would result in removal of the next VMA but we
		 * are not permitted to do so, reduce the operation to merging
		 * prev and vma.
		 */
		if (can_merge_right && !can_merge_remove_vma(next))
			vmg->end = end;

		/* In expand-only case we are already positioned at prev. */
		if (!vmg->just_expand) {
			/* Equivalent to going to the previous range. */
			vma_prev(vmg->vmi);
		}
	}

	/*
	 * Now try to expand adjacent VMA(s). This takes care of removing the
	 * following VMA if we have VMAs on both sides.
	 */
	if (vmg->target && !vma_expand(vmg)) {
		khugepaged_enter_vma(vmg->target, vmg->vm_flags);
		vmg->state = VMA_MERGE_SUCCESS;
		return vmg->target;
	}

	return NULL;
}

#endif /* CONFIG_RUST_VMA_MERGE_NEW_RANGE */

/*
 * vma_merge_copied_range - Attempt to merge a VMA that is being copied by
 * mremap()
 *
 * @vmg: Describes the VMA we are adding, in the copied-to range @vmg->start to
 *       @vmg->end (exclusive), which we try to merge with any adjacent VMAs if
 *       possible.
 *
 * vmg->prev, next, start, end, pgoff should all be relative to the COPIED TO
 * range, i.e. the target range for the VMA.
 *
 * Returns: In instances where no merge was possible, NULL. Otherwise, a pointer
 *          to the VMA we expanded.
 *
 * ASSUMPTIONS: Same as vma_merge_new_range(), except vmg->middle must contain
 *              the copied-from VMA.
 */
static struct vm_area_struct *vma_merge_copied_range(struct vma_merge_struct *vmg)
{
	/* We must have a copied-from VMA. */
	VM_WARN_ON_VMG(!vmg->middle, vmg);

	vmg->copied_from = vmg->middle;
	vmg->middle = NULL;

	/* If not registered for remap, uffd context will be cleared. */
	if (vma_has_uffd_without_event_remap(vmg->copied_from))
		return NULL;

	return vma_merge_new_range(vmg);
}

/*
 * vma_expand - Expand an existing VMA
 *
 * @vmg: Describes a VMA expansion operation.
 *
 * Expand @vma to vmg->start and vmg->end.  Can expand off the start and end.
 * Will expand over vmg->next if it's different from vmg->target and vmg->end ==
 * vmg->next->vm_end.  Checking if the vmg->target can expand and merge with
 * vmg->next needs to be handled by the caller.
 *
 * Returns: 0 on success.
 *
 * ASSUMPTIONS:
 * - The caller must hold a WRITE lock on the mm_struct->mmap_lock.
 * - The caller must have set @vmg->target and @vmg->next.
 */
#ifdef CONFIG_RUST_VMA_MODIFY_STATE

/* Rust directly defines vma_expand(). */

#elif defined(CONFIG_RUST_VMA_EXPAND)

int vma_expand(struct vma_merge_struct *vmg)
{
	return rust_vma_expand(vmg);
}

#else

int vma_expand(struct vma_merge_struct *vmg)
{
	struct vm_area_struct *anon_dup = NULL;
	struct vm_area_struct *target = vmg->target;
	struct vm_area_struct *next = vmg->next;
	bool remove_next = false;
	vma_flags_t sticky_flags =
		vma_flags_and_mask(&vmg->vma_flags, VMA_STICKY_FLAGS);
	vma_flags_t target_sticky;
	int ret = 0;

	mmap_assert_write_locked(vmg->mm);
	vma_start_write(target);

	target_sticky = vma_flags_and_mask(&target->flags, VMA_STICKY_FLAGS);

	if (next && target != next && vmg->end == next->vm_end)
		remove_next = true;

	/* We must have a target. */
	VM_WARN_ON_VMG(!target, vmg);
	/* This should have already been checked by this point. */
	VM_WARN_ON_VMG(remove_next && !can_merge_remove_vma(next), vmg);
	/* Not merging but overwriting any part of next is not handled. */
	VM_WARN_ON_VMG(next && !remove_next &&
		       next != target && vmg->end > next->vm_start, vmg);
	/* Only handles expanding. */
	VM_WARN_ON_VMG(target->vm_start < vmg->start ||
		       target->vm_end > vmg->end, vmg);

	vma_flags_set_mask(&sticky_flags, target_sticky);

	/*
	 * If we are removing the next VMA or copying from a VMA
	 * (e.g. mremap()'ing), we must propagate anon_vma state.
	 *
	 * Note that, by convention, callers ignore OOM for this case, so
	 * we don't need to account for vmg->give_up_on_mm here.
	 */
	if (remove_next)
		ret = dup_anon_vma(target, next, &anon_dup);
	if (!ret && vmg->copied_from)
		ret = dup_anon_vma(target, vmg->copied_from, &anon_dup);
	if (ret)
		return ret;

	if (remove_next) {
		vma_flags_t next_sticky;

		vma_start_write(next);
		vmg->__remove_next = true;

		next_sticky = vma_flags_and_mask(&next->flags, VMA_STICKY_FLAGS);
		vma_flags_set_mask(&sticky_flags, next_sticky);
	}
	if (commit_merge(vmg))
		goto nomem;

	vma_set_flags_mask(target, sticky_flags);
	return 0;

nomem:
	if (anon_dup)
		unlink_anon_vmas(anon_dup);
	/*
	 * If the user requests that we just give upon OOM, we are safe to do so
	 * here, as commit merge provides this contract to us. Nothing has been
	 * changed - no harm no foul, just don't report it.
	 */
	if (!vmg->give_up_on_oom)
		vmg->state = VMA_MERGE_ERROR_NOMEM;
	return -ENOMEM;
}

#endif /* CONFIG_RUST_VMA_MODIFY_STATE */

#ifdef CONFIG_RUST_VMA_EXPAND

void rust_helper_vma_expand_assert_write_locked(struct vma_merge_struct *vmg)
{
	mmap_assert_write_locked(vmg->mm);
}

struct vm_area_struct *
rust_helper_vma_expand_target(struct vma_merge_struct *vmg)
{
	return vmg->target;
}

struct vm_area_struct *
rust_helper_vma_expand_next(struct vma_merge_struct *vmg)
{
	return vmg->next;
}

struct vm_area_struct *
rust_helper_vma_expand_copied_from(struct vma_merge_struct *vmg)
{
	return vmg->copied_from;
}

unsigned long rust_helper_vma_expand_end(struct vma_merge_struct *vmg)
{
	return vmg->end;
}

unsigned long rust_helper_vma_expand_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

void rust_helper_vma_expand_init_sticky(vma_flags_t *sticky,
					struct vma_merge_struct *vmg)
{
	*sticky = vma_flags_and_mask(&vmg->vma_flags, VMA_STICKY_FLAGS);
}

void rust_helper_vma_expand_add_sticky(vma_flags_t *sticky,
				       struct vm_area_struct *vma)
{
	vma_flags_t vma_sticky =
		vma_flags_and_mask(&vma->flags, VMA_STICKY_FLAGS);

	vma_flags_set_mask(sticky, vma_sticky);
}

void rust_helper_vma_expand_apply_sticky(struct vm_area_struct *vma,
					 const vma_flags_t *sticky)
{
	vma_set_flags_mask(vma, *sticky);
}

void rust_helper_vma_expand_validate(struct vma_merge_struct *vmg,
				     struct vm_area_struct *target,
				     struct vm_area_struct *next,
				     bool remove_next)
{
	/* We must have a target. */
	VM_WARN_ON_VMG(!target, vmg);
	/* This should have already been checked by this point. */
	VM_WARN_ON_VMG(remove_next && !can_merge_remove_vma(next), vmg);
	/* Not merging but overwriting any part of next is not handled. */
	VM_WARN_ON_VMG(next && !remove_next &&
		       next != target && vmg->end > next->vm_start, vmg);
	/* Only handles expanding. */
	VM_WARN_ON_VMG(target->vm_start < vmg->start ||
		       target->vm_end > vmg->end, vmg);
}

void rust_helper_vma_expand_start_write(struct vm_area_struct *vma)
{
	vma_start_write(vma);
}

void rust_helper_vma_expand_set_remove_next(struct vma_merge_struct *vmg,
					    bool remove)
{
	vmg->__remove_next = remove;
}

int rust_helper_vma_expand_dup_anon(struct vm_area_struct *target,
				    struct vm_area_struct *src,
				    struct vm_area_struct **anon_dup)
{
	return dup_anon_vma(target, src, anon_dup);
}

int rust_helper_vma_expand_commit(struct vma_merge_struct *vmg)
{
	return commit_merge(vmg);
}

void rust_helper_vma_expand_unlink_anon(struct vm_area_struct *anon_dup)
{
	unlink_anon_vmas(anon_dup);
}

bool rust_helper_vma_expand_give_up_on_oom(struct vma_merge_struct *vmg)
{
	return vmg->give_up_on_oom;
}

void rust_helper_vma_expand_set_nomem(struct vma_merge_struct *vmg)
{
	vmg->state = VMA_MERGE_ERROR_NOMEM;
}

#endif /* CONFIG_RUST_VMA_EXPAND */

#ifdef CONFIG_RUST_VMA_MERGE_NEW_RANGE

void rust_helper_vma_merge_new_range_validate(struct vma_merge_struct *vmg,
					      unsigned long end)
{
	mmap_assert_write_locked(vmg->mm);
	VM_WARN_ON_VMG(vmg->middle, vmg);
	VM_WARN_ON_VMG(vmg->target, vmg);
	VM_WARN_ON_VMG(vma_iter_addr(vmg->vmi) > end, vmg);
}

void rust_helper_vma_merge_new_range_set_nomerge(struct vma_merge_struct *vmg)
{
	vmg->state = VMA_MERGE_NOMERGE;
}

void rust_helper_vma_merge_new_range_set_success(struct vma_merge_struct *vmg)
{
	vmg->state = VMA_MERGE_SUCCESS;
}

bool rust_helper_vma_merge_new_range_is_special(struct vma_merge_struct *vmg)
{
	return vma_flags_test_any_mask(&vmg->vma_flags, VMA_SPECIAL_FLAGS);
}

bool rust_helper_vma_merge_new_range_can_merge_left(struct vma_merge_struct *vmg)
{
	return can_vma_merge_left(vmg);
}

bool rust_helper_vma_merge_new_range_can_merge_right(struct vma_merge_struct *vmg,
						     bool can_merge_left)
{
	return can_vma_merge_right(vmg, can_merge_left);
}

unsigned long
rust_helper_vma_merge_new_range_prev_start(struct vm_area_struct *prev)
{
	return prev->vm_start;
}

unsigned long
rust_helper_vma_merge_new_range_next_end(struct vm_area_struct *next)
{
	return next->vm_end;
}

bool rust_helper_vma_merge_new_range_can_remove_next(struct vm_area_struct *next)
{
	return can_merge_remove_vma(next);
}

void rust_helper_vma_merge_new_range_set_end(struct vma_merge_struct *vmg,
					     unsigned long end)
{
	vmg->end = end;
}

void rust_helper_vma_merge_new_range_set_start(struct vma_merge_struct *vmg,
					       unsigned long start)
{
	vmg->start = start;
}

void rust_helper_vma_merge_new_range_set_target(struct vma_merge_struct *vmg,
						struct vm_area_struct *target)
{
	vmg->target = target;
}

struct vm_area_struct *
rust_helper_vma_merge_new_range_target(struct vma_merge_struct *vmg)
{
	return vmg->target;
}

void rust_helper_vma_merge_new_range_set_start_pgoffs(struct vma_merge_struct *vmg,
						      struct vm_area_struct *vma)
{
	vmg->pgoff = vma_start_pgoff(vma);
	vmg->anon_pgoff = vma_start_anon_pgoff(vma);
}

void rust_helper_vma_merge_new_range_prev(struct vma_merge_struct *vmg)
{
	vma_prev(vmg->vmi);
}

int rust_helper_vma_merge_new_range_expand(struct vma_merge_struct *vmg)
{
	return vma_expand(vmg);
}

void rust_helper_vma_merge_new_range_khugepaged_enter(struct vma_merge_struct *vmg,
						      struct vm_area_struct *target)
{
	khugepaged_enter_vma(target, vmg->vm_flags);
}

#endif /* CONFIG_RUST_VMA_MERGE_NEW_RANGE */

/**
 * vma_shrink() - Shrink the end of a VMA
 * @vmi: The vma iterator
 * @vma: The VMA to modify
 * @end: The new end
 *
 * Note that the caller may only shrink the end of the VMA.
 *
 * Returns: 0 on success, -ENOMEM otherwise
 */
#ifdef CONFIG_RUST_VMA_MODIFY_STATE

/* Rust directly defines vma_shrink(). */

#elif defined(CONFIG_RUST_VMA_SHRINK)

int vma_shrink(struct vma_iterator *vmi, struct vm_area_struct *vma,
	       unsigned long end)
{
	return rust_vma_shrink(vmi, vma, end);
}

#else

int vma_shrink(struct vma_iterator *vmi, struct vm_area_struct *vma,
	       unsigned long end)
{
	struct vma_prepare vp;

	VM_WARN_ON_ONCE(end > vma->vm_end);

	vma_iter_config(vmi, end, vma->vm_end);
	if (vma_iter_prealloc(vmi, NULL))
		return -ENOMEM;

	vma_start_write(vma);

	init_vma_prep(&vp, vma);
	vma_prepare(&vp);
	vma_adjust_trans_huge(vma, vma->vm_start, end, NULL);

	vma_iter_clear(vmi);
	__vma_set_range(vma, vma->vm_start, end);
	vma_complete(&vp, vmi, vma->vm_mm);
	validate_mm(vma->vm_mm);
	return 0;
}

#endif /* CONFIG_RUST_VMA_MODIFY_STATE */

#ifdef CONFIG_RUST_VMA_SHRINK

void rust_helper_vma_shrink_validate(struct vm_area_struct *vma,
				     unsigned long end)
{
	VM_WARN_ON_ONCE(end > vma->vm_end);
}

unsigned long rust_helper_vma_shrink_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

void rust_helper_vma_shrink_iter_config(struct vma_iterator *vmi,
					unsigned long start, unsigned long end)
{
	vma_iter_config(vmi, start, end);
}

int rust_helper_vma_shrink_iter_prealloc(struct vma_iterator *vmi)
{
	return vma_iter_prealloc(vmi, NULL);
}

void rust_helper_vma_shrink_start_write(struct vm_area_struct *vma)
{
	vma_start_write(vma);
}

void rust_helper_vma_shrink_init_prepare(struct vma_prepare *vp,
					 struct vm_area_struct *vma)
{
	init_vma_prep(vp, vma);
}

void rust_helper_vma_shrink_prepare(struct vma_prepare *vp)
{
	vma_prepare(vp);
}

void rust_helper_vma_shrink_adjust_trans_huge(struct vm_area_struct *vma,
					      unsigned long end)
{
	vma_adjust_trans_huge(vma, vma->vm_start, end, NULL);
}

void rust_helper_vma_shrink_iter_clear(struct vma_iterator *vmi)
{
	vma_iter_clear(vmi);
}

void rust_helper_vma_shrink_set_end(struct vm_area_struct *vma,
				    unsigned long end)
{
	__vma_set_range(vma, vma->vm_start, end);
}

void rust_helper_vma_shrink_complete(struct vma_prepare *vp,
				     struct vma_iterator *vmi,
				     struct vm_area_struct *vma)
{
	vma_complete(vp, vmi, vma->vm_mm);
}

void rust_helper_vma_shrink_validate_mm(struct vm_area_struct *vma)
{
	validate_mm(vma->vm_mm);
}

#endif /* CONFIG_RUST_VMA_SHRINK */

static inline void vms_clear_ptes(struct vma_munmap_struct *vms,
		    struct ma_state *mas_detach, bool mm_wr_locked)
{
	struct unmap_desc unmap = {
		.mas = mas_detach,
		.first = vms->vma,
		/* start and end may be different if there is no prev or next vma. */
		.pg_start = vms->unmap_start,
		.pg_end = vms->unmap_end,
		.vma_start = vms->start,
		.vma_end = vms->end,
		/*
		 * The tree limits and reset differ from the normal case since it's a
		 * side-tree
		 */
		.tree_reset = 1,
		.tree_end = vms->vma_count,
		/*
		 * We can free page tables without write-locking mmap_lock because VMAs
		 * were isolated before we downgraded mmap_lock.
		 */
		.mm_wr_locked = mm_wr_locked,
	};

	if (!vms->clear_ptes) /* Nothing to do */
		return;

	mas_set(mas_detach, 1);
	unmap_region(&unmap);
	vms->clear_ptes = false;
}

static void vms_clean_up_area(struct vma_munmap_struct *vms,
		struct ma_state *mas_detach)
{
	struct vm_area_struct *vma;

	if (!vms->nr_pages)
		return;

	vms_clear_ptes(vms, mas_detach, true);
	mas_set(mas_detach, 0);
	mas_for_each(mas_detach, vma, ULONG_MAX)
		vma_close(vma);
}

/*
 * vms_complete_munmap_vmas() - Finish the munmap() operation
 * @vms: The vma munmap struct
 * @mas_detach: The maple state of the detached vmas
 *
 * This updates the mm_struct, unmaps the region, frees the resources
 * used for the munmap() and may downgrade the lock - if requested.  Everything
 * needed to be done once the vma maple tree is updated.
 */
#ifdef CONFIG_RUST_VMA_MUNMAP_COMPLETE

static void init_rust_vma_munmap_complete_state(struct rust_vma_munmap_complete_state *state,
						struct vma_munmap_struct *vms,
						struct ma_state *mas_detach)
{
	state->mm = current->mm;
	state->first = vms->vma;
	state->mas_detach = mas_detach;
	state->start = vms->start;
	state->end = vms->end;
	state->unmap_start = vms->unmap_start;
	state->unmap_end = vms->unmap_end;
	state->vma_count = vms->vma_count;
	state->unlock = vms->unlock;
	state->clear_ptes = vms->clear_ptes;
	state->nr_pages = vms->nr_pages;
	state->locked_vm = vms->locked_vm;
	state->nr_accounted = vms->nr_accounted;
	state->exec_vm = vms->exec_vm;
	state->stack_vm = vms->stack_vm;
	state->data_vm = vms->data_vm;
}

static void vms_complete_munmap_vmas(struct vma_munmap_struct *vms,
				     struct ma_state *mas_detach)
{
	struct rust_vma_munmap_complete_state state;

	init_rust_vma_munmap_complete_state(&state, vms, mas_detach);
	rust_vma_munmap_complete(&state);
}

#else

static void vms_complete_munmap_vmas(struct vma_munmap_struct *vms,
		struct ma_state *mas_detach)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm;

	mm = current->mm;
	mm->map_count -= vms->vma_count;
	mm->locked_vm -= vms->locked_vm;
	if (vms->unlock)
		mmap_write_downgrade(mm);

	if (!vms->nr_pages)
		return;

	vms_clear_ptes(vms, mas_detach, !vms->unlock);
	/* Update high watermark before we lower total_vm */
	update_hiwater_vm(mm);
	/* Stat accounting */
	WRITE_ONCE(mm->total_vm, READ_ONCE(mm->total_vm) - vms->nr_pages);
	/* Paranoid bookkeeping */
	VM_WARN_ON(vms->exec_vm > mm->exec_vm);
	VM_WARN_ON(vms->stack_vm > mm->stack_vm);
	VM_WARN_ON(vms->data_vm > mm->data_vm);
	mm->exec_vm -= vms->exec_vm;
	mm->stack_vm -= vms->stack_vm;
	mm->data_vm -= vms->data_vm;

	/* Remove and clean up vmas */
	mas_set(mas_detach, 0);
	mas_for_each(mas_detach, vma, ULONG_MAX)
		remove_vma(vma);

	vm_unacct_memory(vms->nr_accounted);
	validate_mm(mm);
	if (vms->unlock)
		mmap_read_unlock(mm);

	__mt_destroy(mas_detach->tree);
}

#endif /* CONFIG_RUST_VMA_MUNMAP_COMPLETE */

/*
 * reattach_vmas() - Undo any munmap work and free resources
 * @mas_detach: The maple state with the detached maple tree
 *
 * Reattach any detached vmas and free up the maple tree used to track the vmas.
 */
#ifdef CONFIG_RUST_VMA_MUNMAP_COMPLETE

static void reattach_vmas(struct ma_state *mas_detach)
{
	rust_vma_munmap_reattach(mas_detach);
}

#else

static void reattach_vmas(struct ma_state *mas_detach)
{
	struct vm_area_struct *vma;

	mas_set(mas_detach, 0);
	mas_for_each(mas_detach, vma, ULONG_MAX)
		vma_mark_attached(vma);

	__mt_destroy(mas_detach->tree);
}

#endif /* CONFIG_RUST_VMA_MUNMAP_COMPLETE */

/*
 * vms_gather_munmap_vmas() - Put all VMAs within a range into a maple tree
 * for removal at a later date.  Handles splitting first and last if necessary
 * and marking the vmas as isolated.
 *
 * @vms: The vma munmap struct
 * @mas_detach: The maple state tracking the detached tree
 *
 * Return: 0 on success, error otherwise
 */
#ifdef CONFIG_RUST_VMA_MUNMAP_GATHER

static void init_rust_gather_state(struct rust_vma_munmap_gather_state *state,
				   struct vma_munmap_struct *vms,
				   struct ma_state *mas_detach)
{
	state->vmi = vms->vmi;
	state->first = vms->vma;
	state->prev = vms->prev;
	state->next = vms->next;
	state->uf = vms->uf;
	state->mas_detach = mas_detach;
	state->start = vms->start;
	state->end = vms->end;
	state->unmap_start = vms->unmap_start;
	state->unmap_end = vms->unmap_end;
	state->vma_count = vms->vma_count;
	state->clear_ptes = vms->clear_ptes;
	state->nr_pages = vms->nr_pages;
	state->locked_vm = vms->locked_vm;
	state->nr_accounted = vms->nr_accounted;
	state->exec_vm = vms->exec_vm;
	state->stack_vm = vms->stack_vm;
	state->data_vm = vms->data_vm;
}

static void copy_rust_gather_state(struct vma_munmap_struct *vms,
				   const struct rust_vma_munmap_gather_state *state)
{
	vms->prev = state->prev;
	vms->next = state->next;
	vms->unmap_start = state->unmap_start;
	vms->unmap_end = state->unmap_end;
	vms->vma_count = state->vma_count;
	vms->clear_ptes = state->clear_ptes;
	vms->nr_pages = state->nr_pages;
	vms->locked_vm = state->locked_vm;
	vms->nr_accounted = state->nr_accounted;
	vms->exec_vm = state->exec_vm;
	vms->stack_vm = state->stack_vm;
	vms->data_vm = state->data_vm;
}

static int vms_gather_munmap_vmas(struct vma_munmap_struct *vms,
				  struct ma_state *mas_detach)
{
	struct rust_vma_munmap_gather_state state;
	int error;

	init_rust_gather_state(&state, vms, mas_detach);
	error = rust_vma_munmap_gather(&state);
	copy_rust_gather_state(vms, &state);
	return error;
}

#else

static int vms_gather_munmap_vmas(struct vma_munmap_struct *vms,
		struct ma_state *mas_detach)
{
	struct vm_area_struct *next = NULL;
	int error;

	/*
	 * If we need to split any vma, do it now to save pain later.
	 * Does it split the first one?
	 */
	if (vms->start > vms->vma->vm_start) {

		/*
		 * Make sure that map_count on return from munmap() will
		 * not exceed its limit; but let map_count go just above
		 * its limit temporarily, to help free resources as expected.
		 */
		if (vms->end < vms->vma->vm_end &&
		    vms->vma->vm_mm->map_count >= get_sysctl_max_map_count()) {
			error = -ENOMEM;
			goto map_count_exceeded;
		}

		/* Don't bother splitting the VMA if we can't unmap it anyway */
		if (vma_is_sealed(vms->vma)) {
			error = -EPERM;
			goto start_split_failed;
		}

		error = __split_vma(vms->vmi, vms->vma, vms->start, 1);
		if (error)
			goto start_split_failed;
	}
	vms->prev = vma_prev(vms->vmi);
	if (vms->prev)
		vms->unmap_start = vms->prev->vm_end;

	/*
	 * Detach a range of VMAs from the mm. Using next as a temp variable as
	 * it is always overwritten.
	 */
	for_each_vma_range(*(vms->vmi), next, vms->end) {
		long nrpages;

		if (vma_is_sealed(next)) {
			error = -EPERM;
			goto modify_vma_failed;
		}
		/* Does it split the end? */
		if (next->vm_end > vms->end) {
			error = __split_vma(vms->vmi, next, vms->end, 0);
			if (error)
				goto end_split_failed;
		}
		vma_start_write(next);
		mas_set(mas_detach, vms->vma_count++);
		error = mas_store_gfp(mas_detach, next, GFP_KERNEL);
		if (error)
			goto munmap_gather_failed;

		vma_mark_detached(next);
		nrpages = vma_pages(next);

		vms->nr_pages += nrpages;
		if (vma_test(next, VMA_LOCKED_BIT))
			vms->locked_vm += nrpages;

		if (vma_test(next, VMA_ACCOUNT_BIT))
			vms->nr_accounted += nrpages;

		if (is_exec_mapping(next->vm_flags))
			vms->exec_vm += nrpages;
		else if (is_stack_mapping(next->vm_flags))
			vms->stack_vm += nrpages;
		else if (is_data_mapping_vma_flags(&next->flags))
			vms->data_vm += nrpages;

		if (vms->uf) {
			/*
			 * If userfaultfd_unmap_prep returns an error the vmas
			 * will remain split, but userland will get a
			 * highly unexpected error anyway. This is no
			 * different than the case where the first of the two
			 * __split_vma fails, but we don't undo the first
			 * split, despite we could. This is unlikely enough
			 * failure that it's not worth optimizing it for.
			 */
			error = userfaultfd_unmap_prep(next, vms->start,
						       vms->end, vms->uf);
			if (error)
				goto userfaultfd_error;
		}
#ifdef CONFIG_DEBUG_VM_MAPLE_TREE
		BUG_ON(next->vm_start < vms->start);
		BUG_ON(next->vm_start > vms->end);
#endif
	}

	vms->next = vma_next(vms->vmi);
	if (vms->next)
		vms->unmap_end = vms->next->vm_start;

#if defined(CONFIG_DEBUG_VM_MAPLE_TREE)
	/* Make sure no VMAs are about to be lost. */
	{
		MA_STATE(test, mas_detach->tree, 0, 0);
		struct vm_area_struct *vma_mas, *vma_test;
		int test_count = 0;

		vma_iter_set(vms->vmi, vms->start);
		rcu_read_lock();
		vma_test = mas_find(&test, vms->vma_count - 1);
		for_each_vma_range(*(vms->vmi), vma_mas, vms->end) {
			BUG_ON(vma_mas != vma_test);
			test_count++;
			vma_test = mas_next(&test, vms->vma_count - 1);
		}
		rcu_read_unlock();
		BUG_ON(vms->vma_count != test_count);
	}
#endif

	while (vma_iter_addr(vms->vmi) > vms->start)
		vma_iter_prev_range(vms->vmi);

	vms->clear_ptes = true;
	return 0;

userfaultfd_error:
munmap_gather_failed:
end_split_failed:
modify_vma_failed:
	reattach_vmas(mas_detach);
start_split_failed:
map_count_exceeded:
	return error;
}

#endif /* CONFIG_RUST_VMA_MUNMAP_GATHER */

/*
 * init_vma_munmap() - Initializer wrapper for vma_munmap_struct
 * @vms: The vma munmap struct
 * @vmi: The vma iterator
 * @vma: The first vm_area_struct to munmap
 * @start: The aligned start address to munmap
 * @end: The aligned end address to munmap
 * @uf: The userfaultfd list_head
 * @unlock: Unlock after the operation.  Only unlocked on success
 */
static void init_vma_munmap(struct vma_munmap_struct *vms,
		struct vma_iterator *vmi, struct vm_area_struct *vma,
		unsigned long start, unsigned long end, struct list_head *uf,
		bool unlock)
{
	vms->vmi = vmi;
	vms->vma = vma;
	if (vma) {
		vms->start = start;
		vms->end = end;
	} else {
		vms->start = vms->end = 0;
	}
	vms->unlock = unlock;
	vms->uf = uf;
	vms->vma_count = 0;
	vms->nr_pages = vms->locked_vm = vms->nr_accounted = 0;
	vms->exec_vm = vms->stack_vm = vms->data_vm = 0;
	vms->unmap_start = FIRST_USER_ADDRESS;
	vms->unmap_end = USER_PGTABLES_CEILING;
	vms->clear_ptes = false;
}

/*
 * do_vmi_align_munmap() - munmap the aligned region from @start to @end.
 * @vmi: The vma iterator
 * @vma: The starting vm_area_struct
 * @mm: The mm_struct
 * @start: The aligned start address to munmap.
 * @end: The aligned end address to munmap.
 * @uf: The userfaultfd list_head
 * @unlock: Set to true to drop the mmap_lock.  unlocking only happens on
 * success.
 *
 * Return: 0 on success and drops the lock if so directed, error and leaves the
 * lock held otherwise.
 */
#ifndef CONFIG_RUST_VMA_MUNMAP_COMPLETE
int do_vmi_align_munmap(struct vma_iterator *vmi, struct vm_area_struct *vma,
		struct mm_struct *mm, unsigned long start, unsigned long end,
		struct list_head *uf, bool unlock)
{
	struct maple_tree mt_detach;
	MA_STATE(mas_detach, &mt_detach, 0, 0);
	mt_init_flags(&mt_detach, vmi->mas.tree->ma_flags & MT_FLAGS_LOCK_MASK);
	mt_on_stack(mt_detach);
	struct vma_munmap_struct vms;
	int error;

	init_vma_munmap(&vms, vmi, vma, start, end, uf, unlock);
	error = vms_gather_munmap_vmas(&vms, &mas_detach);
	if (error)
		goto gather_failed;

	error = vma_iter_clear_gfp(vmi, start, end, GFP_KERNEL);
	if (error)
		goto clear_tree_failed;

	/* Point of no return */
	vms_complete_munmap_vmas(&vms, &mas_detach);
	return 0;

clear_tree_failed:
	reattach_vmas(&mas_detach);
gather_failed:
	validate_mm(mm);
	return error;
}
#endif /* !CONFIG_RUST_VMA_MUNMAP_COMPLETE */

#ifdef CONFIG_RUST_VMA_MUNMAP_COMPLETE

int rust_helper_vma_munmap_align_run(struct vma_iterator *vmi,
				     struct vm_area_struct *vma,
				     struct mm_struct *mm,
				     unsigned long start, unsigned long end,
				     struct list_head *uf, bool unlock,
				     int (*run)(struct rust_vma_munmap_align_state *state))
{
	struct rust_vma_munmap_align_state state = {
		.mm = mm,
	};

	mt_init_flags(&state.mt_detach,
		      vmi->mas.tree->ma_flags & MT_FLAGS_LOCK_MASK);
	mt_on_stack(state.mt_detach);
	mas_init(&state.mas_detach, &state.mt_detach, 0);
	init_vma_munmap(&state.vms, vmi, vma, start, end, uf, unlock);
	return run(&state);
}

void rust_helper_vma_munmap_adjust_counts(struct mm_struct *mm, int vma_count,
					  unsigned long locked_vm)
{
	mm->map_count -= vma_count;
	mm->locked_vm -= locked_vm;
}

void rust_helper_vma_munmap_downgrade(struct mm_struct *mm)
{
	mmap_write_downgrade(mm);
}

void rust_helper_vma_munmap_clear_ptes(const struct rust_vma_munmap_complete_state *state)
{
	struct unmap_desc unmap = {
		.mas = state->mas_detach,
		.first = state->first,
		.pg_start = state->unmap_start,
		.pg_end = state->unmap_end,
		.vma_start = state->start,
		.vma_end = state->end,
		.tree_reset = 1,
		.tree_end = state->vma_count,
		.mm_wr_locked = !state->unlock,
	};

	mas_set(state->mas_detach, 1);
	unmap_region(&unmap);
}

void rust_helper_vma_munmap_update_hiwater(struct mm_struct *mm)
{
	update_hiwater_vm(mm);
}

void rust_helper_vma_munmap_sub_total_vm(struct mm_struct *mm,
					 unsigned long pages)
{
	WRITE_ONCE(mm->total_vm, READ_ONCE(mm->total_vm) - pages);
}

void rust_helper_vma_munmap_adjust_stats(struct mm_struct *mm,
					 unsigned long exec_vm,
					 unsigned long stack_vm,
					 unsigned long data_vm)
{
	VM_WARN_ON(exec_vm > mm->exec_vm);
	VM_WARN_ON(stack_vm > mm->stack_vm);
	VM_WARN_ON(data_vm > mm->data_vm);
	mm->exec_vm -= exec_vm;
	mm->stack_vm -= stack_vm;
	mm->data_vm -= data_vm;
}

void rust_helper_vma_munmap_mas_reset(struct ma_state *mas_detach)
{
	mas_set(mas_detach, 0);
}

struct vm_area_struct *
rust_helper_vma_munmap_mas_find(struct ma_state *mas_detach)
{
	return mas_find(mas_detach, ULONG_MAX);
}

void rust_helper_vma_munmap_remove_vma(struct vm_area_struct *vma)
{
	remove_vma(vma);
}

void rust_helper_vma_munmap_unaccount(unsigned long pages)
{
	vm_unacct_memory(pages);
}

void rust_helper_vma_munmap_validate(struct mm_struct *mm)
{
	validate_mm(mm);
}

void rust_helper_vma_munmap_read_unlock(struct mm_struct *mm)
{
	mmap_read_unlock(mm);
}

void rust_helper_vma_munmap_mark_attached(struct vm_area_struct *vma)
{
	vma_mark_attached(vma);
}

void rust_helper_vma_munmap_destroy_tree(struct ma_state *mas_detach)
{
	__mt_destroy(mas_detach->tree);
}

int rust_helper_vma_munmap_align_gather(struct rust_vma_munmap_align_state *state)
{
	return vms_gather_munmap_vmas(&state->vms, &state->mas_detach);
}

int rust_helper_vma_munmap_align_clear_tree(struct rust_vma_munmap_align_state *state)
{
	return vma_iter_clear_gfp(state->vms.vmi, state->vms.start,
				  state->vms.end, GFP_KERNEL);
}

void rust_helper_vma_munmap_align_snapshot(struct rust_vma_munmap_align_state *state,
					   struct rust_vma_munmap_complete_state *snapshot)
{
	init_rust_vma_munmap_complete_state(snapshot, &state->vms,
					    &state->mas_detach);
}

void rust_helper_vma_munmap_align_validate(struct rust_vma_munmap_align_state *state)
{
	validate_mm(state->mm);
}

#endif /* CONFIG_RUST_VMA_MUNMAP_COMPLETE */

#ifdef CONFIG_RUST_VMA_MUNMAP_GATHER

unsigned long rust_helper_vma_munmap_vma_start(struct vm_area_struct *vma)
{
	return vma->vm_start;
}

unsigned long rust_helper_vma_munmap_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

int rust_helper_vma_munmap_map_count(struct vm_area_struct *vma)
{
	return vma->vm_mm->map_count;
}

int rust_helper_vma_munmap_max_map_count(void)
{
	return get_sysctl_max_map_count();
}

bool rust_helper_vma_munmap_vma_is_sealed(struct vm_area_struct *vma)
{
	return vma_is_sealed(vma);
}

int rust_helper_vma_munmap_split(struct vma_iterator *vmi,
				 struct vm_area_struct *vma,
				 unsigned long address, bool new_below)
{
	return __split_vma(vmi, vma, address, new_below);
}

struct vm_area_struct *
rust_helper_vma_munmap_prev(struct vma_iterator *vmi)
{
	return vma_prev(vmi);
}

struct vm_area_struct *
rust_helper_vma_munmap_find(struct vma_iterator *vmi, unsigned long end)
{
	return vma_find(vmi, end);
}

void rust_helper_vma_munmap_start_write(struct vm_area_struct *vma)
{
	vma_start_write(vma);
}

void rust_helper_vma_munmap_mas_set(struct ma_state *mas_detach, int index)
{
	mas_set(mas_detach, index);
}

int rust_helper_vma_munmap_mas_store(struct ma_state *mas_detach,
				     struct vm_area_struct *vma)
{
	return mas_store_gfp(mas_detach, vma, GFP_KERNEL);
}

void rust_helper_vma_munmap_mark_detached(struct vm_area_struct *vma)
{
	vma_mark_detached(vma);
}

unsigned long rust_helper_vma_munmap_vma_pages(struct vm_area_struct *vma)
{
	return vma_pages(vma);
}

unsigned int rust_helper_vma_munmap_vma_flags(struct vm_area_struct *vma)
{
	unsigned int flags = 0;

	if (vma_test(vma, VMA_LOCKED_BIT))
		flags |= RUST_VMA_MUNMAP_VMA_LOCKED;
	if (vma_test(vma, VMA_ACCOUNT_BIT))
		flags |= RUST_VMA_MUNMAP_VMA_ACCOUNTED;
	return flags;
}

enum rust_vma_munmap_account_kind
rust_helper_vma_munmap_account_kind(struct vm_area_struct *vma)
{
	if (is_exec_mapping(vma->vm_flags))
		return RUST_VMA_MUNMAP_ACCOUNT_EXEC;
	if (is_stack_mapping(vma->vm_flags))
		return RUST_VMA_MUNMAP_ACCOUNT_STACK;
	if (is_data_mapping_vma_flags(&vma->flags))
		return RUST_VMA_MUNMAP_ACCOUNT_DATA;
	return RUST_VMA_MUNMAP_ACCOUNT_NONE;
}

int rust_helper_vma_munmap_userfault_prep(struct vm_area_struct *vma,
					  unsigned long start,
					  unsigned long end,
					  struct list_head *uf)
{
	return userfaultfd_unmap_prep(vma, start, end, uf);
}

struct vm_area_struct *
rust_helper_vma_munmap_next(struct vma_iterator *vmi)
{
	return vma_next(vmi);
}

void rust_helper_vma_munmap_debug_check_vma(struct vm_area_struct *vma,
					    unsigned long start,
					    unsigned long end)
{
#ifdef CONFIG_DEBUG_VM_MAPLE_TREE
	BUG_ON(vma->vm_start < start);
	BUG_ON(vma->vm_start > end);
#else
	(void)vma;
	(void)start;
	(void)end;
#endif
}

void rust_helper_vma_munmap_debug_gather(struct rust_vma_munmap_gather_state *state)
{
#if defined(CONFIG_DEBUG_VM_MAPLE_TREE)
	MA_STATE(test, state->mas_detach->tree, 0, 0);
	struct vm_area_struct *vma_mas, *vma_test;
	int test_count = 0;

	vma_iter_set(state->vmi, state->start);
	rcu_read_lock();
	vma_test = mas_find(&test, state->vma_count - 1);
	for_each_vma_range(*state->vmi, vma_mas, state->end) {
		BUG_ON(vma_mas != vma_test);
		test_count++;
		vma_test = mas_next(&test, state->vma_count - 1);
	}
	rcu_read_unlock();
	BUG_ON(state->vma_count != test_count);
#else
	(void)state;
#endif
}

unsigned long rust_helper_vma_munmap_iter_addr(struct vma_iterator *vmi)
{
	return vma_iter_addr(vmi);
}

void rust_helper_vma_munmap_iter_prev_range(struct vma_iterator *vmi)
{
	vma_iter_prev_range(vmi);
}

#endif /* CONFIG_RUST_VMA_MUNMAP_GATHER */

#ifdef CONFIG_RUST_VMA_UNMAP

struct mm_struct *rust_helper_vma_unmap_current_mm(void)
{
	return current->mm;
}

void rust_helper_vma_unmap_iterator_init(struct vma_iterator *vmi,
					 struct mm_struct *mm,
					 unsigned long start)
{
	vma_iter_init(vmi, mm, start);
}

void rust_helper_vma_unmap_state_init(struct rust_vma_unmap_state *state,
				      struct mm_struct *mm,
				      unsigned long start)
{
	rust_helper_vma_unmap_iterator_init(&state->vmi, mm, start);
	INIT_LIST_HEAD(&state->userfaultfd);
}

int rust_helper_vma_unmap_write_lock_killable(struct mm_struct *mm)
{
	return mmap_write_lock_killable(mm);
}

void rust_helper_vma_unmap_write_unlock(struct mm_struct *mm)
{
	mmap_write_unlock(mm);
}

unsigned long rust_helper_vma_unmap_task_size(void)
{
	return TASK_SIZE;
}

struct vm_area_struct *
rust_helper_vma_unmap_find(struct vma_iterator *vmi, unsigned long end)
{
	return vma_find(vmi, end);
}

int rust_helper_vma_unmap_align(struct vma_iterator *vmi,
				struct vm_area_struct *vma,
				struct mm_struct *mm,
				unsigned long start, unsigned long end,
				struct list_head *uf, bool unlock)
{
	return do_vmi_align_munmap(vmi, vma, mm, start, end, uf, unlock);
}

void rust_helper_vma_unmap_userfault_complete(struct mm_struct *mm,
					      struct list_head *uf)
{
	userfaultfd_unmap_complete(mm, uf);
}

#endif /* CONFIG_RUST_VMA_UNMAP */

/*
 * do_vmi_munmap() - munmap a given range.
 * @vmi: The vma iterator
 * @mm: The mm_struct
 * @start: The start address to munmap
 * @len: The length of the range to munmap
 * @uf: The userfaultfd list_head
 * @unlock: set to true if the user wants to drop the mmap_lock on success
 *
 * This function takes a @mas that is either pointing to the previous VMA or set
 * to MA_START and sets it up to remove the mapping(s).  The @len will be
 * aligned.
 *
 * Return: 0 on success and drops the lock if so directed, error and leaves the
 * lock held otherwise.
 */
#ifndef CONFIG_RUST_VMA_UNMAP
int do_vmi_munmap(struct vma_iterator *vmi, struct mm_struct *mm,
		  unsigned long start, size_t len, struct list_head *uf,
		  bool unlock)
{
	unsigned long end;
	struct vm_area_struct *vma;

	if ((offset_in_page(start)) || start > TASK_SIZE || len > TASK_SIZE-start)
		return -EINVAL;

	end = start + PAGE_ALIGN(len);
	if (end == start)
		return -EINVAL;

	/* Find the first overlapping VMA */
	vma = vma_find(vmi, end);
	if (!vma) {
		if (unlock)
			mmap_write_unlock(mm);
		return 0;
	}

	return do_vmi_align_munmap(vmi, vma, mm, start, end, uf, unlock);
}
#endif /* !CONFIG_RUST_VMA_UNMAP */

/*
 * We are about to modify one or multiple of a VMA's flags, policy, userfaultfd
 * context and anonymous VMA name within the range [start, end).
 *
 * As a result, we might be able to merge the newly modified VMA range with an
 * adjacent VMA with identical properties.
 *
 * If no merge is possible and the range does not span the entirety of the VMA,
 * we then need to split the VMA to accommodate the change.
 *
 * The function returns either the merged VMA, the original VMA if a split was
 * required instead, or an error if the split failed.
 */
#ifdef CONFIG_RUST_VMA_MODIFY_STATE

/* Rust directly defines vma_modify(). */

#elif defined(CONFIG_RUST_VMA_MODIFY)
struct vm_area_struct *vma_modify(struct vma_merge_struct *vmg)
{
	return rust_vma_modify(vmg);
}

#else
struct vm_area_struct *vma_modify(struct vma_merge_struct *vmg)
{
	struct vm_area_struct *vma = vmg->middle;
	unsigned long start = vmg->start;
	unsigned long end = vmg->end;
	struct vm_area_struct *merged;

	/* First, try to merge. */
	merged = vma_merge_existing_range(vmg);
	if (merged)
		return merged;
	if (vmg_nomem(vmg))
		return ERR_PTR(-ENOMEM);

	/*
	 * Split can fail for reasons other than OOM, so if the user requests
	 * this it's probably a mistake.
	 */
	VM_WARN_ON(vmg->give_up_on_oom &&
		   (vma->vm_start != start || vma->vm_end != end));

	/* Split any preceding portion of the VMA. */
	if (vma->vm_start < start) {
		int err = split_vma(vmg->vmi, vma, start, 1);

		if (err)
			return ERR_PTR(err);
	}

	/* Split any trailing portion of the VMA. */
	if (vma->vm_end > end) {
		int err = split_vma(vmg->vmi, vma, end, 0);

		if (err)
			return ERR_PTR(err);
	}

	return vma;
}
#endif /* CONFIG_RUST_VMA_MODIFY_STATE */

#ifdef CONFIG_RUST_VMA_MODIFY

struct vm_area_struct *
rust_helper_vma_modify_middle(struct vma_merge_struct *vmg)
{
	return vmg->middle;
}

unsigned long rust_helper_vma_modify_start(struct vma_merge_struct *vmg)
{
	return vmg->start;
}

unsigned long rust_helper_vma_modify_end(struct vma_merge_struct *vmg)
{
	return vmg->end;
}

struct vm_area_struct *
rust_helper_vma_modify_merge(struct vma_merge_struct *vmg)
{
	return vma_merge_existing_range(vmg);
}

int rust_helper_vma_modify_backup_error(struct vma_merge_struct *vmg)
{
	return vmg_nomem(vmg) ? -ENOMEM : 0;
}

void
rust_helper_vma_modify_warn_if_give_up_on_oom(struct vma_merge_struct *vmg)
{
	VM_WARN_ON(vmg->give_up_on_oom &&
		   (vmg->middle->vm_start != vmg->start ||
		    vmg->middle->vm_end != vmg->end));
}

unsigned long rust_helper_vma_modify_vma_start(struct vm_area_struct *vma)
{
	return vma->vm_start;
}

unsigned long rust_helper_vma_modify_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

int rust_helper_vma_modify_split(struct vma_merge_struct *vmg,
				 struct vm_area_struct *vma,
				 unsigned long addr, int new_below)
{
	return split_vma(vmg->vmi, vma, addr, new_below);
}

struct vm_area_struct *rust_helper_vma_modify_error(int err)
{
	return ERR_PTR(err);
}

#endif /* CONFIG_RUST_VMA_MODIFY */

struct vm_area_struct *vma_modify_flags(struct vma_iterator *vmi,
		struct vm_area_struct *prev, struct vm_area_struct *vma,
		unsigned long start, unsigned long end,
		vma_flags_t *vma_flags_ptr)
{
	VMG_VMA_STATE(vmg, vmi, prev, vma, start, end);
	const vma_flags_t vma_flags = *vma_flags_ptr;
	struct vm_area_struct *ret;

	vmg.vma_flags = vma_flags;

	ret = vma_modify(&vmg);
	if (IS_ERR(ret))
		return ret;

	/*
	 * For a merge to succeed, the flags must match those
	 * requested. However, sticky flags may have been retained, so propagate
	 * them to the caller.
	 */
	if (vmg.state == VMA_MERGE_SUCCESS)
		*vma_flags_ptr = ret->flags;
	return ret;
}

struct vm_area_struct *vma_modify_name(struct vma_iterator *vmi,
		struct vm_area_struct *prev, struct vm_area_struct *vma,
		unsigned long start, unsigned long end,
		struct anon_vma_name *new_name)
{
	VMG_VMA_STATE(vmg, vmi, prev, vma, start, end);

	vmg.anon_name = new_name;

	return vma_modify(&vmg);
}

struct vm_area_struct *vma_modify_policy(struct vma_iterator *vmi,
		struct vm_area_struct *prev, struct vm_area_struct *vma,
		unsigned long start, unsigned long end,
		struct mempolicy *new_pol)
{
	VMG_VMA_STATE(vmg, vmi, prev, vma, start, end);

	vmg.policy = new_pol;

	return vma_modify(&vmg);
}

struct vm_area_struct *vma_modify_flags_uffd(struct vma_iterator *vmi,
		struct vm_area_struct *prev, struct vm_area_struct *vma,
		unsigned long start, unsigned long end,
		const vma_flags_t *vma_flags, struct vm_userfaultfd_ctx new_ctx,
		bool give_up_on_oom)
{
	VMG_VMA_STATE(vmg, vmi, prev, vma, start, end);

	vmg.vma_flags = *vma_flags;
	vmg.uffd_ctx = new_ctx;
	if (give_up_on_oom)
		vmg.give_up_on_oom = true;

	return vma_modify(&vmg);
}

/*
 * Expand vma by delta bytes, potentially merging with an immediately adjacent
 * VMA with identical properties.
 */
struct vm_area_struct *vma_merge_extend(struct vma_iterator *vmi,
					struct vm_area_struct *vma,
					unsigned long delta)
{
	VMG_VMA_STATE(vmg, vmi, vma, vma, vma->vm_end, vma->vm_end + delta);

	vmg.next = vma_iter_next_rewind(vmi, NULL);
	vmg.middle = NULL; /* We use the VMA to populate VMG fields only. */

	return vma_merge_new_range(&vmg);
}

void unlink_file_vma_batch_init(struct unlink_vma_file_batch *vb)
{
	vb->count = 0;
}

static void unlink_file_vma_batch_process(struct unlink_vma_file_batch *vb)
{
	struct address_space *mapping;
	int i;

	mapping = vb->vmas[0]->vm_file->f_mapping;
	i_mmap_lock_write(mapping);
	for (i = 0; i < vb->count; i++) {
		VM_WARN_ON_ONCE(vb->vmas[i]->vm_file->f_mapping != mapping);
		__remove_shared_vm_struct(vb->vmas[i], mapping);
	}
	i_mmap_unlock_write(mapping);

	unlink_file_vma_batch_init(vb);
}

void unlink_file_vma_batch_add(struct unlink_vma_file_batch *vb,
			       struct vm_area_struct *vma)
{
	if (vma->vm_file == NULL)
		return;

	if ((vb->count > 0 && vb->vmas[0]->vm_file != vma->vm_file) ||
	    vb->count == ARRAY_SIZE(vb->vmas))
		unlink_file_vma_batch_process(vb);

	vb->vmas[vb->count] = vma;
	vb->count++;
}

void unlink_file_vma_batch_final(struct unlink_vma_file_batch *vb)
{
	if (vb->count > 0)
		unlink_file_vma_batch_process(vb);
}

static void vma_link_file(struct vm_area_struct *vma, bool hold_rmap_lock)
{
	struct file *file = vma->vm_file;
	struct address_space *mapping;

	if (file) {
		mapping = file->f_mapping;
		i_mmap_lock_write(mapping);
		__vma_link_file(vma, mapping);
		if (!hold_rmap_lock)
			i_mmap_unlock_write(mapping);
	}
}

static int vma_link(struct mm_struct *mm, struct vm_area_struct *vma)
{
	VMA_ITERATOR(vmi, mm, 0);

	vma_iter_config(&vmi, vma->vm_start, vma->vm_end);
	if (vma_iter_prealloc(&vmi, vma))
		return -ENOMEM;

	vma_start_write(vma);
	vma_iter_store_new(&vmi, vma);
	vma_link_file(vma, /* hold_rmap_lock= */false);
	mm->map_count++;
	validate_mm(mm);
	return 0;
}

/*
 * Copy the vma structure to a new location in the same mm,
 * prior to moving page table entries, to effect an mremap move.
 */
#ifdef CONFIG_RUST_VMA_MODIFY_STATE

void rust_helper_vma_modify_state_init(struct rust_vma_copy_state *state,
				       struct vm_area_struct **vmap,
				       unsigned long addr, unsigned long len,
				       pgoff_t pgoff, pgoff_t anon_pgoff,
				       bool *need_rmap_locks, bool keep_source)
{
	struct vm_area_struct *vma = *vmap;

	VMA_ITERATOR(vmi, vma->vm_mm, addr);
	VMG_VMA_STATE(vmg, &vmi, NULL, vma, addr, addr + len);

	*state = (struct rust_vma_copy_state){
		.vmap = vmap,
		.vma = vma,
		.mm = vma->vm_mm,
		.vmi = vmi,
		.vmg = vmg,
		.old_vma_start = vma->vm_start,
		.addr = addr,
		.len = len,
		.pgoff = pgoff,
		.anon_pgoff = anon_pgoff,
		.need_rmap_locks = need_rmap_locks,
		.keep_source = keep_source,
	};
	state->vmg.vmi = &state->vmi;
}

/* Rust directly defines copy_vma(). */

#elif defined(CONFIG_RUST_VMA_COPY)

struct vm_area_struct *copy_vma(struct vm_area_struct **vmap,
				unsigned long addr, unsigned long len,
				pgoff_t pgoff, pgoff_t anon_pgoff,
				bool *need_rmap_locks, bool keep_source)
{
	struct vm_area_struct *vma = *vmap;

	VMA_ITERATOR(vmi, vma->vm_mm, addr);
	VMG_VMA_STATE(vmg, &vmi, NULL, vma, addr, addr + len);
	struct rust_vma_copy_state state = {
		.vmap = vmap,
		.vma = vma,
		.mm = vma->vm_mm,
		.vmi = vmi,
		.vmg = vmg,
		.old_vma_start = vma->vm_start,
		.addr = addr,
		.len = len,
		.pgoff = pgoff,
		.anon_pgoff = anon_pgoff,
		.need_rmap_locks = need_rmap_locks,
		.keep_source = keep_source,
	};

	state.vmg.vmi = &state.vmi;
	return rust_vma_copy(&state);
}

#else

struct vm_area_struct *copy_vma(struct vm_area_struct **vmap,
	unsigned long addr, unsigned long len, pgoff_t pgoff,
	pgoff_t anon_pgoff, bool *need_rmap_locks, bool keep_source)
{
	struct vm_area_struct *vma = *vmap;
	unsigned long old_vma_start = vma->vm_start;
	struct mm_struct *mm = vma->vm_mm;
	struct vm_area_struct *new_vma;
	bool can_self_merge = false;
	VMA_ITERATOR(vmi, mm, addr);
	VMG_VMA_STATE(vmg, &vmi, NULL, vma, addr, addr + len);

	/*
	 * If a vma has not yet been faulted, update its anonymous pgoff to
	 * match the new location to increase its chance of merging.
	 */
	if (!vma->anon_vma) {
		anon_pgoff = addr >> PAGE_SHIFT;

		if (vma_is_anonymous(vma)) {
			pgoff = anon_pgoff;
			can_self_merge = true;
		}
	}

	/*
	 * If the VMA we are copying might contain a uprobe PTE, ensure
	 * that we do not establish one upon merge. Otherwise, when mremap()
	 * moves page tables, it will orphan the newly created PTE.
	 */
	if (vma->vm_file)
		vmg.skip_vma_uprobe = true;

	new_vma = find_vma_prev(mm, addr, &vmg.prev);
	if (new_vma && new_vma->vm_start < addr + len)
		return NULL;	/* should never get here */

	vmg.pgoff = pgoff;
	vmg.anon_pgoff = anon_pgoff;
	vmg.next = vma_iter_next_rewind(&vmi, NULL);

	/*
	 * If the original VMA is kept (MREMAP_DONTUNMAP), the source and
	 * destination VMA must be treated distinctly.
	 *
	 * A merge violates this, so in this case disallow a self-merge.
	 */
	if (can_self_merge && keep_source) {
		if (vmg.prev == vma)
			vmg.prev = NULL;
		if (vmg.next == vma)
			vmg.next = NULL;
		can_self_merge = false;
	}

	new_vma = vma_merge_copied_range(&vmg);

	if (new_vma) {
		/* Self-merged and VMA replaced. */
		if (unlikely(new_vma->vm_start < old_vma_start &&
			     new_vma->vm_end > old_vma_start)) {
			/*
			 * The only way a VMA can both self-merge and be
			 * replaced is if the remap places the new VMA
			 * immediately prior to its old self ('next') and
			 * immediately after another VMA ('prev') causing the
			 * next to be removed and prev to be expanded to cover
			 * the entire range.
			 *
			 * This should only be possible if the anonymous page
			 * offset was updated, i.e. the VMA is unfaulted.
			 */
			VM_WARN_ON_ONCE_VMA(!can_self_merge, new_vma);
			*vmap = vma = new_vma;
		}
		*need_rmap_locks =
			(vma_start_pgoff(new_vma) <= vma_start_pgoff(vma));
	} else {
		new_vma = vm_area_dup(vma);
		if (!new_vma)
			goto out;
		vma_set_range(new_vma, addr, addr + len, pgoff, anon_pgoff);
		if (vma_dup_policy(vma, new_vma))
			goto out_free_vma;
		if (anon_vma_clone(new_vma, vma, VMA_OP_REMAP))
			goto out_free_mempol;
		if (new_vma->vm_file)
			get_file(new_vma->vm_file);
		if (new_vma->vm_ops && new_vma->vm_ops->open)
			new_vma->vm_ops->open(new_vma);
		if (vma_link(mm, new_vma))
			goto out_vma_link;
		*need_rmap_locks = false;
	}
	return new_vma;

out_vma_link:
	fixup_hugetlb_reservations(new_vma);
	vma_close(new_vma);

	if (new_vma->vm_file)
		fput(new_vma->vm_file);

	unlink_anon_vmas(new_vma);
out_free_mempol:
	mpol_put(vma_policy(new_vma));
out_free_vma:
	vm_area_free(new_vma);
out:
	return NULL;
}

#endif /* CONFIG_RUST_VMA_COPY */

#ifdef CONFIG_RUST_VMA_COPY

bool rust_helper_vma_copy_has_anon_vma(struct rust_vma_copy_state *state)
{
	return state->vma->anon_vma;
}

bool rust_helper_vma_copy_is_anonymous(struct rust_vma_copy_state *state)
{
	return vma_is_anonymous(state->vma);
}

unsigned long
rust_helper_vma_copy_page_index(struct rust_vma_copy_state *state)
{
	return state->addr >> PAGE_SHIFT;
}

void rust_helper_vma_copy_set_anon_pgoff(struct rust_vma_copy_state *state,
					 unsigned long anon_pgoff)
{
	state->anon_pgoff = anon_pgoff;
}

void rust_helper_vma_copy_set_pgoff(struct rust_vma_copy_state *state,
				    unsigned long pgoff)
{
	state->pgoff = pgoff;
}

void rust_helper_vma_copy_set_can_self_merge(struct rust_vma_copy_state *state,
					     bool can_self_merge)
{
	state->can_self_merge = can_self_merge;
}

bool rust_helper_vma_copy_source_has_file(struct rust_vma_copy_state *state)
{
	return state->vma->vm_file;
}

bool rust_helper_vma_copy_has_file(struct vm_area_struct *vma)
{
	return vma->vm_file;
}

void rust_helper_vma_copy_skip_uprobe(struct rust_vma_copy_state *state)
{
	state->vmg.skip_vma_uprobe = true;
}

struct vm_area_struct *
rust_helper_vma_copy_find_prev(struct rust_vma_copy_state *state)
{
	return find_vma_prev(state->mm, state->addr, &state->vmg.prev);
}

unsigned long rust_helper_vma_copy_range_end(struct rust_vma_copy_state *state)
{
	return state->addr + state->len;
}

unsigned long rust_helper_vma_copy_vma_start(struct vm_area_struct *vma)
{
	return vma->vm_start;
}

unsigned long rust_helper_vma_copy_vma_end(struct vm_area_struct *vma)
{
	return vma->vm_end;
}

void rust_helper_vma_copy_prepare_merge(struct rust_vma_copy_state *state)
{
	state->vmg.pgoff = state->pgoff;
	state->vmg.anon_pgoff = state->anon_pgoff;
	state->vmg.next = vma_iter_next_rewind(&state->vmi, NULL);
}

bool rust_helper_vma_copy_keep_source(struct rust_vma_copy_state *state)
{
	return state->keep_source;
}

struct vm_area_struct *
rust_helper_vma_copy_source(struct rust_vma_copy_state *state)
{
	return state->vma;
}

struct vm_area_struct *
rust_helper_vma_copy_prev(struct rust_vma_copy_state *state)
{
	return state->vmg.prev;
}

struct vm_area_struct *
rust_helper_vma_copy_next(struct rust_vma_copy_state *state)
{
	return state->vmg.next;
}

void rust_helper_vma_copy_clear_prev(struct rust_vma_copy_state *state)
{
	state->vmg.prev = NULL;
}

void rust_helper_vma_copy_clear_next(struct rust_vma_copy_state *state)
{
	state->vmg.next = NULL;
}

void rust_helper_vma_copy_clear_self_merge(struct rust_vma_copy_state *state)
{
	state->can_self_merge = false;
}

struct vm_area_struct *
rust_helper_vma_copy_merge(struct rust_vma_copy_state *state)
{
	return vma_merge_copied_range(&state->vmg);
}

unsigned long
rust_helper_vma_copy_old_start(struct rust_vma_copy_state *state)
{
	return state->old_vma_start;
}

void rust_helper_vma_copy_warn_replaced_self(struct rust_vma_copy_state *state,
					     struct vm_area_struct *vma)
{
	VM_WARN_ON_ONCE_VMA(!state->can_self_merge, vma);
}

void rust_helper_vma_copy_replace_source(struct rust_vma_copy_state *state,
					 struct vm_area_struct *vma)
{
	state->vma = vma;
	*state->vmap = vma;
}

unsigned long
rust_helper_vma_copy_start_pgoff(struct vm_area_struct *vma)
{
	return vma_start_pgoff(vma);
}

void rust_helper_vma_copy_set_need_rmap_locks(struct rust_vma_copy_state *state,
					      bool need_rmap_locks)
{
	*state->need_rmap_locks = need_rmap_locks;
}

struct vm_area_struct *
rust_helper_vma_copy_dup(struct rust_vma_copy_state *state)
{
	return vm_area_dup(state->vma);
}

void rust_helper_vma_copy_set_range(struct rust_vma_copy_state *state,
				    struct vm_area_struct *vma)
{
	vma_set_range(vma, state->addr, state->addr + state->len,
		      state->pgoff, state->anon_pgoff);
}

int rust_helper_vma_copy_dup_policy(struct rust_vma_copy_state *state,
				    struct vm_area_struct *vma)
{
	return vma_dup_policy(state->vma, vma);
}

int rust_helper_vma_copy_anon_clone(struct rust_vma_copy_state *state,
				    struct vm_area_struct *vma)
{
	return anon_vma_clone(vma, state->vma, VMA_OP_REMAP);
}

bool rust_helper_vma_copy_has_open(struct vm_area_struct *vma)
{
	return vma->vm_ops && vma->vm_ops->open;
}

void rust_helper_vma_copy_get_file(struct vm_area_struct *vma)
{
	get_file(vma->vm_file);
}

void rust_helper_vma_copy_open(struct vm_area_struct *vma)
{
	vma->vm_ops->open(vma);
}

int rust_helper_vma_copy_link(struct rust_vma_copy_state *state,
			      struct vm_area_struct *vma)
{
	return vma_link(state->mm, vma);
}

void rust_helper_vma_copy_fixup_hugetlb(struct vm_area_struct *vma)
{
	fixup_hugetlb_reservations(vma);
}

void rust_helper_vma_copy_close(struct vm_area_struct *vma)
{
	vma_close(vma);
}

void rust_helper_vma_copy_fput(struct vm_area_struct *vma)
{
	fput(vma->vm_file);
}

void rust_helper_vma_copy_unlink_anon(struct vm_area_struct *vma)
{
	unlink_anon_vmas(vma);
}

void rust_helper_vma_copy_policy_put(struct vm_area_struct *vma)
{
	mpol_put(vma_policy(vma));
}

void rust_helper_vma_copy_free(struct vm_area_struct *vma)
{
	vm_area_free(vma);
}

#endif /* CONFIG_RUST_VMA_COPY */

/*
 * Rough compatibility check to quickly see if it's even worth looking
 * at sharing an anon_vma.
 *
 * They need to have the same vm_file, and the flags can only differ
 * in things that mprotect may change.
 *
 * NOTE! The fact that we share an anon_vma doesn't _have_ to mean that
 * we can merge the two vma's. For example, we refuse to merge a vma if
 * there is a vm_ops->close() function, because that indicates that the
 * driver is doing some kind of reference counting. But that doesn't
 * really matter for the anon_vma sharing case.
 */
#ifndef CONFIG_RUST_ANON_VMA_STATE

static int anon_vma_compatible(struct vm_area_struct *a, struct vm_area_struct *b)
{
	vma_flags_t diff = vma_flags_diff_pair(&a->flags, &b->flags);

	/* Ignore flags that mprotect() can change. */
	vma_flags_clear_mask(&diff, VMA_ACCESS_FLAGS);
	/* Ignore flags that do not impact merging. */
	vma_flags_clear_mask(&diff, VMA_IGNORE_MERGE_FLAGS);

	/* Must be adjacent. */
	if (a->vm_end != b->vm_start)
		return false;
	/* Must have matching policy. */
	if (!mpol_equal(vma_policy(a), vma_policy(b)))
		return false;
	/* Must both be anon or map the same file (MAP_PRIVATE case). */
	if (a->vm_file != b->vm_file)
		return false;
	/* Flags must be equivalent modulo mprotect(). */
	if (!vma_flags_empty(&diff))
		return false;
	/* Page offset must align. */
	if (vma_end_pgoff(a) != vma_start_pgoff(b))
		return false;
	/* Only reached from anon path, so either MAP_PRIVATE file or anon. */
	if (vma_end_anon_pgoff(a) != vma_start_anon_pgoff(b))
		return false;
	return true;
}

/*
 * Do some basic sanity checking to see if we can re-use the anon_vma
 * from 'old'. The 'a'/'b' vma's are in VM order - one of them will be
 * the same as 'old', the other will be the new one that is trying
 * to share the anon_vma.
 *
 * NOTE! This runs with mmap_lock held for reading, so it is possible that
 * the anon_vma of 'old' is concurrently in the process of being set up
 * by another page fault trying to merge _that_. But that's ok: if it
 * is being set up, that automatically means that it will be a singleton
 * acceptable for merging, so we can do all of this optimistically. But
 * we do that READ_ONCE() to make sure that we never re-load the pointer.
 *
 * The READ_ONCE() establishes an address dependency between anon_vma and
 * any access to its fields, which pairs with the assignment to
 * vma->anon_vma performed with release semantics in __anon_vma_prepare().
 *
 * This is especially important as anon_vma's are SLAB_TYPESAFE_BY_RCU so
 * accessing an uninitialised anon_vma's fields may result in a UAF.
 *
 * IOW: that the "list_is_singular()" test on the anon_vma_chain only
 * matters for the 'stable anon_vma' case (ie the thing we want to avoid
 * is to return an anon_vma that is "complex" due to having gone through
 * a fork).
 *
 * We also make sure that the two vma's are compatible (adjacent,
 * and with the same memory policies). That's all stable, even with just
 * a read lock on the mmap_lock.
 */
static struct anon_vma *reusable_anon_vma(struct vm_area_struct *old,
					  struct vm_area_struct *a,
					  struct vm_area_struct *b)
{
	if (anon_vma_compatible(a, b)) {
		/* Paired with a memory barrier in __anon_vma_prepare(). */
		struct anon_vma *anon_vma = READ_ONCE(old->anon_vma);

		if (anon_vma && list_is_singular(&old->anon_vma_chain))
			return anon_vma;
	}
	return NULL;
}

#endif /* !CONFIG_RUST_ANON_VMA_STATE */

#ifdef CONFIG_RUST_ANON_VMA_STATE

struct vm_area_struct *
rust_helper_anon_vma_state_vma_next_neighbor(struct vm_area_struct *vma)
{
	VMA_ITERATOR(vmi, vma->vm_mm, vma->vm_end);

	return vma_iter_load(&vmi);
}

struct vm_area_struct *
rust_helper_anon_vma_state_vma_prev_neighbor(struct vm_area_struct *vma)
{
	VMA_ITERATOR(vmi, vma->vm_mm, vma->vm_end);
	struct vm_area_struct *prev;

	vma_iter_load(&vmi);
	prev = vma_prev(&vmi);
	VM_BUG_ON_VMA(prev != vma, vma);
	return vma_prev(&vmi);
}

bool rust_helper_anon_vma_state_flags_compatible(struct vm_area_struct *a,
						 struct vm_area_struct *b)
{
	vma_flags_t diff = vma_flags_diff_pair(&a->flags, &b->flags);

	vma_flags_clear_mask(&diff, VMA_ACCESS_FLAGS);
	vma_flags_clear_mask(&diff, VMA_IGNORE_MERGE_FLAGS);
	return vma_flags_empty(&diff);
}

bool rust_helper_anon_vma_state_mempolicy_equal(struct vm_area_struct *a,
						struct vm_area_struct *b)
{
	return mpol_equal(vma_policy(a), vma_policy(b));
}

bool rust_helper_anon_vma_state_file_equal(struct vm_area_struct *a,
					   struct vm_area_struct *b)
{
	return a->vm_file == b->vm_file;
}

bool rust_helper_anon_vma_state_vmas_adjacent(struct vm_area_struct *a,
					      struct vm_area_struct *b)
{
	return a->vm_end == b->vm_start;
}

bool rust_helper_anon_vma_state_offsets_compatible(struct vm_area_struct *a,
						   struct vm_area_struct *b)
{
	return vma_end_pgoff(a) == vma_start_pgoff(b) &&
	       vma_end_anon_pgoff(a) == vma_start_anon_pgoff(b);
}

#endif /* CONFIG_RUST_ANON_VMA_STATE */

/*
 * find_mergeable_anon_vma is used by anon_vma_prepare, to check
 * neighbouring vmas for a suitable anon_vma, before it goes off
 * to allocate a new anon_vma.  It checks because a repetitive
 * sequence of mprotects and faults may otherwise lead to distinct
 * anon_vmas being allocated, preventing vma merge in subsequent
 * mprotect.
 */
#ifndef CONFIG_RUST_ANON_VMA_STATE

struct anon_vma *find_mergeable_anon_vma(struct vm_area_struct *vma)
{
	struct anon_vma *anon_vma = NULL;
	struct vm_area_struct *prev, *next;
	VMA_ITERATOR(vmi, vma->vm_mm, vma->vm_end);

	/* Try next first. */
	next = vma_iter_load(&vmi);
	if (next) {
		anon_vma = reusable_anon_vma(next, vma, next);
		if (anon_vma)
			return anon_vma;
	}

	prev = vma_prev(&vmi);
	VM_BUG_ON_VMA(prev != vma, vma);
	prev = vma_prev(&vmi);
	/* Try prev next. */
	if (prev)
		anon_vma = reusable_anon_vma(prev, prev, vma);

	/*
	 * We might reach here with anon_vma == NULL if we can't find
	 * any reusable anon_vma.
	 * There's no absolute need to look only at touching neighbours:
	 * we could search further afield for "compatible" anon_vmas.
	 * But it would probably just be a waste of time searching,
	 * or lead to too many vmas hanging off the same anon_vma.
	 * We're trying to allow mprotect remerging later on,
	 * not trying to minimize memory used for anon_vmas.
	 */
	return anon_vma;
}

#endif /* !CONFIG_RUST_ANON_VMA_STATE */

static bool vm_ops_needs_writenotify(const struct vm_operations_struct *vm_ops)
{
	return vm_ops && (vm_ops->page_mkwrite || vm_ops->pfn_mkwrite);
}

static bool vma_is_shared_writable(struct vm_area_struct *vma)
{
	return vma_test_all(vma, VMA_WRITE_BIT, VMA_SHARED_BIT);
}

static bool vma_fs_can_writeback(struct vm_area_struct *vma)
{
	/* No managed pages to writeback. */
	if (vma_test(vma, VMA_PFNMAP_BIT))
		return false;

	return vma->vm_file && vma->vm_file->f_mapping &&
		mapping_can_writeback(vma->vm_file->f_mapping);
}

/*
 * Does this VMA require the underlying folios to have their dirty state
 * tracked?
 */
bool vma_needs_dirty_tracking(struct vm_area_struct *vma)
{
	/* Only shared, writable VMAs require dirty tracking. */
	if (!vma_is_shared_writable(vma))
		return false;

	/* Does the filesystem need to be notified? */
	if (vm_ops_needs_writenotify(vma->vm_ops))
		return true;

	/*
	 * Even if the filesystem doesn't indicate a need for writenotify, if it
	 * can writeback, dirty tracking is still required.
	 */
	return vma_fs_can_writeback(vma);
}

/*
 * Some shared mappings will want the pages marked read-only
 * to track write events. If so, we'll downgrade vm_page_prot
 * to the private version (using protection_map[] without the
 * VM_SHARED bit).
 */
bool vma_wants_writenotify(struct vm_area_struct *vma, pgprot_t vm_page_prot)
{
	/* If it was private or non-writable, the write bit is already clear */
	if (!vma_is_shared_writable(vma))
		return false;

	/* The backer wishes to know when pages are first written to? */
	if (vm_ops_needs_writenotify(vma->vm_ops))
		return true;

	/* The open routine did something to the protections that pgprot_modify
	 * won't preserve? */
	if (pgprot_val(vm_page_prot) !=
	    pgprot_val(vma_pgprot_modify(vm_page_prot, vma->flags)))
		return false;

	/*
	 * Do we need to track softdirty? hugetlb does not support softdirty
	 * tracking yet.
	 */
	if (vma_soft_dirty_enabled(vma) && !is_vm_hugetlb_page(vma))
		return true;

	/* Do we need write faults for uffd-wp tracking? */
	if (userfaultfd_wp(vma))
		return true;

	/* Can the mapping track the dirty pages? */
	return vma_fs_can_writeback(vma);
}

static DEFINE_MUTEX(mm_all_locks_mutex);

static void vm_lock_anon_vma(struct mm_struct *mm, struct anon_vma *anon_vma)
{
	if (!test_bit(0, (unsigned long *) &anon_vma->root->rb_root.rb_root.rb_node)) {
		/*
		 * The LSB of head.next can't change from under us
		 * because we hold the mm_all_locks_mutex.
		 */
		down_write_nest_lock(&anon_vma->root->rwsem, &mm->mmap_lock);
		/*
		 * We can safely modify head.next after taking the
		 * anon_vma->root->rwsem. If some other vma in this mm shares
		 * the same anon_vma we won't take it again.
		 *
		 * No need of atomic instructions here, head.next
		 * can't change from under us thanks to the
		 * anon_vma->root->rwsem.
		 */
		if (__test_and_set_bit(0, (unsigned long *)
				       &anon_vma->root->rb_root.rb_root.rb_node))
			BUG();
	}
}

static void vm_lock_mapping(struct mm_struct *mm, struct address_space *mapping)
{
	if (!test_bit(AS_MM_ALL_LOCKS, &mapping->flags)) {
		/*
		 * AS_MM_ALL_LOCKS can't change from under us because
		 * we hold the mm_all_locks_mutex.
		 *
		 * Operations on ->flags have to be atomic because
		 * even if AS_MM_ALL_LOCKS is stable thanks to the
		 * mm_all_locks_mutex, there may be other cpus
		 * changing other bitflags in parallel to us.
		 */
		if (test_and_set_bit(AS_MM_ALL_LOCKS, &mapping->flags))
			BUG();
		down_write_nest_lock(&mapping->i_mmap_rwsem, &mm->mmap_lock);
	}
}

/*
 * This operation locks against the VM for all pte/vma/mm related
 * operations that could ever happen on a certain mm. This includes
 * vmtruncate, try_to_unmap, and all page faults.
 *
 * The caller must take the mmap_lock in write mode before calling
 * mm_take_all_locks(). The caller isn't allowed to release the
 * mmap_lock until mm_drop_all_locks() returns.
 *
 * mmap_lock in write mode is required in order to block all operations
 * that could modify pagetables and free pages without need of
 * altering the vma layout. It's also needed in write mode to avoid new
 * anon_vmas to be associated with existing vmas.
 *
 * A single task can't take more than one mm_take_all_locks() in a row
 * or it would deadlock.
 *
 * The LSB in anon_vma->rb_root.rb_node and the AS_MM_ALL_LOCKS bitflag in
 * mapping->flags avoid to take the same lock twice, if more than one
 * vma in this mm is backed by the same anon_vma or address_space.
 *
 * We take locks in following order, accordingly to comment at beginning
 * of mm/rmap.c:
 *   - all hugetlbfs_i_mmap_rwsem_key locks (aka mapping->i_mmap_rwsem for
 *     hugetlb mapping);
 *   - all vmas marked locked
 *   - all i_mmap_rwsem locks;
 *   - all anon_vma->rwseml
 *
 * We can take all locks within these types randomly because the VM code
 * doesn't nest them and we protected from parallel mm_take_all_locks() by
 * mm_all_locks_mutex.
 *
 * mm_take_all_locks() and mm_drop_all_locks are expensive operations
 * that may have to take thousand of locks.
 *
 * mm_take_all_locks() can fail if it's interrupted by signals.
 */
int mm_take_all_locks(struct mm_struct *mm)
{
	struct vm_area_struct *vma;
	struct anon_vma_chain *avc;
	VMA_ITERATOR(vmi, mm, 0);

	mmap_assert_write_locked(mm);

	mutex_lock(&mm_all_locks_mutex);

	/*
	 * vma_start_write() does not have a complement in mm_drop_all_locks()
	 * because vma_start_write() is always asymmetrical; it marks a VMA as
	 * being written to until mmap_write_unlock() or mmap_write_downgrade()
	 * is reached.
	 */
	for_each_vma(vmi, vma) {
		if (signal_pending(current))
			goto out_unlock;
		vma_start_write(vma);
	}

	vma_iter_init(&vmi, mm, 0);
	for_each_vma(vmi, vma) {
		if (signal_pending(current))
			goto out_unlock;
		if (vma->vm_file && vma->vm_file->f_mapping &&
				is_vm_hugetlb_page(vma))
			vm_lock_mapping(mm, vma->vm_file->f_mapping);
	}

	vma_iter_init(&vmi, mm, 0);
	for_each_vma(vmi, vma) {
		if (signal_pending(current))
			goto out_unlock;
		if (vma->vm_file && vma->vm_file->f_mapping &&
				!is_vm_hugetlb_page(vma))
			vm_lock_mapping(mm, vma->vm_file->f_mapping);
	}

	vma_iter_init(&vmi, mm, 0);
	for_each_vma(vmi, vma) {
		if (signal_pending(current))
			goto out_unlock;
		if (vma->anon_vma)
			list_for_each_entry(avc, &vma->anon_vma_chain, same_vma)
				vm_lock_anon_vma(mm, avc->anon_vma);
	}

	return 0;

out_unlock:
	mm_drop_all_locks(mm);
	return -EINTR;
}

static void vm_unlock_anon_vma(struct anon_vma *anon_vma)
{
	if (test_bit(0, (unsigned long *) &anon_vma->root->rb_root.rb_root.rb_node)) {
		/*
		 * The LSB of head.next can't change to 0 from under
		 * us because we hold the mm_all_locks_mutex.
		 *
		 * We must however clear the bitflag before unlocking
		 * the vma so the users using the anon_vma->rb_root will
		 * never see our bitflag.
		 *
		 * No need of atomic instructions here, head.next
		 * can't change from under us until we release the
		 * anon_vma->root->rwsem.
		 */
		if (!__test_and_clear_bit(0, (unsigned long *)
					  &anon_vma->root->rb_root.rb_root.rb_node))
			BUG();
		anon_vma_unlock_write(anon_vma);
	}
}

static void vm_unlock_mapping(struct address_space *mapping)
{
	if (test_bit(AS_MM_ALL_LOCKS, &mapping->flags)) {
		/*
		 * AS_MM_ALL_LOCKS can't change to 0 from under us
		 * because we hold the mm_all_locks_mutex.
		 */
		i_mmap_unlock_write(mapping);
		if (!test_and_clear_bit(AS_MM_ALL_LOCKS,
					&mapping->flags))
			BUG();
	}
}

/*
 * The mmap_lock cannot be released by the caller until
 * mm_drop_all_locks() returns.
 */
void mm_drop_all_locks(struct mm_struct *mm)
{
	struct vm_area_struct *vma;
	struct anon_vma_chain *avc;
	VMA_ITERATOR(vmi, mm, 0);

	mmap_assert_write_locked(mm);
	BUG_ON(!mutex_is_locked(&mm_all_locks_mutex));

	for_each_vma(vmi, vma) {
		if (vma->anon_vma)
			list_for_each_entry(avc, &vma->anon_vma_chain, same_vma)
				vm_unlock_anon_vma(avc->anon_vma);
		if (vma->vm_file && vma->vm_file->f_mapping)
			vm_unlock_mapping(vma->vm_file->f_mapping);
	}

	mutex_unlock(&mm_all_locks_mutex);
}

/*
 * We account for memory if it's a private writeable mapping,
 * not hugepages and VM_NORESERVE wasn't set.
 */
static bool accountable_mapping(struct mmap_state *map)
{
	const struct file *file = map->file;

	/*
	 * hugetlb has its own accounting separate from the core VM
	 * VM_HUGETLB may not be set yet so we cannot check for that flag.
	 */
	if (file && is_file_hugepages(file))
		return false;

	return vma_flags_test(&map->vma_flags, VMA_WRITE_BIT) &&
		!vma_flags_test_any(&map->vma_flags, VMA_NORESERVE_BIT,
				    VMA_SHARED_BIT);
}

/*
 * vms_abort_munmap_vmas() - Undo as much as possible from an aborted munmap()
 * operation.
 * @vms: The vma unmap structure
 * @mas_detach: The maple state with the detached maple tree
 *
 * Reattach any detached vmas, free up the maple tree used to track the vmas.
 * If that's not possible because the ptes are cleared (and vm_ops->closed() may
 * have been called), then a NULL is written over the vmas and the vmas are
 * removed (munmap() completed).
 */
static void vms_abort_munmap_vmas(struct vma_munmap_struct *vms,
		struct ma_state *mas_detach)
{
	struct ma_state *mas = &vms->vmi->mas;

	if (!vms->nr_pages)
		return;

	if (vms->clear_ptes)
		return reattach_vmas(mas_detach);

	/*
	 * Aborting cannot just call the vm_ops open() because they are often
	 * not symmetrical and state data has been lost.  Resort to the old
	 * failure method of leaving a gap where the MAP_FIXED mapping failed.
	 */
	mas_set_range(mas, vms->start, vms->end - 1);
	mas_store_gfp(mas, NULL, GFP_KERNEL|__GFP_NOFAIL);
	/* Clean up the insertion of the unfortunate gap */
	vms_complete_munmap_vmas(vms, mas_detach);
}

static void update_ksm_flags(struct mmap_state *map)
{
	map->vma_flags = ksm_vma_flags(map->mm, map->file, map->vma_flags);
}

static void set_desc_from_map(struct vm_area_desc *desc,
		const struct mmap_state *map)
{
	desc->start = map->addr;
	desc->end = map->end;

	desc->pgoff = map->pgoff;
	desc->vm_file = map->file;
	desc->vma_flags = map->vma_flags;
	desc->page_prot = map->page_prot;
}

#ifndef CONFIG_RUST_MMAP_REGION_SETUP
/*
 * __mmap_setup() - Prepare to gather any overlapping VMAs that need to be
 * unmapped once the map operation is completed, check limits, account mapping
 * and clean up any pre-existing VMAs.
 *
 * As a result it sets up the @map and @desc objects.
 *
 * @map: Mapping state.
 * @desc: VMA descriptor
 * @uf:  Userfaultfd context list.
 *
 * Returns: 0 on success, error code otherwise.
 */
static int __mmap_setup(struct mmap_state *map, struct vm_area_desc *desc,
			struct list_head *uf)
{
	int error;
	struct vma_iterator *vmi = map->vmi;
	struct vma_munmap_struct *vms = &map->vms;

	/* Find the first overlapping VMA and initialise unmap state. */
	vms->vma = vma_find(vmi, map->end);
	init_vma_munmap(vms, vmi, vms->vma, map->addr, map->end, uf,
			/* unlock = */ false);

	/* OK, we have overlapping VMAs - prepare to unmap them. */
	if (vms->vma) {
		mt_init_flags(&map->mt_detach,
			      vmi->mas.tree->ma_flags & MT_FLAGS_LOCK_MASK);
		mt_on_stack(map->mt_detach);
		mas_init(&map->mas_detach, &map->mt_detach, /* addr = */ 0);
		/* Prepare to unmap any existing mapping in the area */
		error = vms_gather_munmap_vmas(vms, &map->mas_detach);
		if (error) {
			/* On error VMAs will already have been reattached. */
			vms->nr_pages = 0;
			return error;
		}

		map->next = vms->next;
		map->prev = vms->prev;
	} else {
		map->next = vma_iter_next_rewind(vmi, &map->prev);
	}

	/* Check against address space limit. */
	if (!may_expand_vm(map->mm, &map->vma_flags, map->pglen - vms->nr_pages))
		return -ENOMEM;

	/* Private writable mapping: check memory availability. */
	if (accountable_mapping(map)) {
		const unsigned long uncharged = map->pglen - vms->nr_accounted;

		/* Charge only what's not already charged by mappings we replace. */
		if (uncharged) {
			error = security_vm_enough_memory_mm(map->mm, uncharged);
			if (error)
				return error;
		}

		/* Our new mapping owns the entire charge now. */
		map->charged = map->pglen;
		vms->nr_accounted = 0;
		vma_flags_set(&map->vma_flags, VMA_ACCOUNT_BIT);
	}

	/*
	 * Clear PTEs while the vma is still in the tree so that rmap
	 * cannot race with the freeing later in the truncate scenario.
	 * This is also needed for mmap_file(), which is why vm_ops
	 * close function is called.
	 */
	vms_clean_up_area(vms, &map->mas_detach);

	set_desc_from_map(desc, map);
	return 0;
}
#endif /* CONFIG_RUST_MMAP_REGION_SETUP */


#ifndef CONFIG_RUST_MMAP_REGION_FILE
static int __mmap_new_file_vma(struct mmap_state *map,
			       struct vm_area_struct *vma)
{
	struct vma_iterator *vmi = map->vmi;
	int error;

	vma->vm_file = map->file;
	if (!map->file_doesnt_need_get)
		get_file(map->file);

	if (!map->file->f_op->mmap)
		return 0;

	error = mmap_file(vma->vm_file, vma);
	if (error) {
		UNMAP_STATE(unmap, vmi, vma, vma->vm_start, vma->vm_end,
			    map->prev, map->next);
		fput(vma->vm_file);
		vma->vm_file = NULL;

		vma_iter_set(vmi, vma->vm_end);
		/* Undo any partial mapping done by a device driver. */
		unmap_region(&unmap);
		return error;
	}

	/* Drivers cannot alter the address of the VMA. */
	WARN_ON_ONCE(map->addr != vma->vm_start);
	/*
	 * Drivers should not permit writability when previously it was
	 * disallowed.
	 */
	VM_WARN_ON_ONCE(!vma_flags_same_pair(&map->vma_flags, &vma->flags) &&
			!vma_flags_test(&map->vma_flags, VMA_MAYWRITE_BIT) &&
			vma_test(vma, VMA_MAYWRITE_BIT));

	map->file = vma->vm_file;
	map->vma_flags = vma->flags;

	return 0;
}
#endif /* CONFIG_RUST_MMAP_REGION_FILE */

#ifndef CONFIG_RUST_MMAP_REGION_NEW_VMA
/*
 * __mmap_new_vma() - Allocate a new VMA for the region, as merging was not
 * possible.
 *
 * @map:  Mapping state.
 * @vmap: Output pointer for the new VMA.
 * @action: Any mmap_prepare action that is still to complete.
 *
 * Returns: Zero on success, or an error.
 */
static int __mmap_new_vma(struct mmap_state *map, struct vm_area_struct **vmap,
	struct mmap_action *action)
{
	const bool is_anon = !map->file &&
		!vma_flags_test(&map->vma_flags, VMA_SHARED_BIT);
	struct vma_iterator *vmi = map->vmi;
	int error = 0;
	struct vm_area_struct *vma;

	/*
	 * Determine the object being mapped and call the appropriate
	 * specific mapper. the address has already been validated, but
	 * not unmapped, but the maps are removed from the list.
	 */
	vma = vm_area_alloc(map->mm);
	if (!vma)
		return -ENOMEM;

	vma_iter_config(vmi, map->addr, map->end);

	if (is_anon)
		vma_set_anonymous(vma);

	vma_set_range(vma, map->addr, map->end, map->pgoff, map->anon_pgoff);
	vma->flags = map->vma_flags;
	vma->vm_page_prot = map->page_prot;

	if (vma_iter_prealloc(vmi, vma)) {
		error = -ENOMEM;
		goto free_vma;
	}

	/* Invoke callbacks. */
	if (map->file)
		error = __mmap_new_file_vma(map, vma);
	else if (!is_anon)
		error = shmem_zero_setup(vma);

	if (error)
		goto free_iter_vma;

	if (!map->check_ksm_early) {
		update_ksm_flags(map);
		vma->flags = map->vma_flags;
	}

#ifdef CONFIG_SPARC64
	/* TODO: Fix SPARC ADI! */
	WARN_ON_ONCE(!arch_validate_flags(map->vm_flags));
#endif

	/* Lock the VMA since it is modified after insertion into VMA tree */
	vma_start_write(vma);
	vma_iter_store_new(vmi, vma);
	map->mm->map_count++;
	vma_link_file(vma, action->hide_from_rmap_until_complete);

	/*
	 * vma_merge_new_range() calls khugepaged_enter_vma() too, the below
	 * call covers the non-merge case.
	 */
	if (!vma_is_anonymous(vma))
		khugepaged_enter_vma(vma, map->vm_flags);
	*vmap = vma;
	return 0;

free_iter_vma:
	vma_iter_free(vmi);
free_vma:
	vm_area_free(vma);
	return error;
}
#endif /* CONFIG_RUST_MMAP_REGION_NEW_VMA */

/*
 * __mmap_complete() - Unmap any VMAs we overlap, account memory mapping
 *                     statistics, handle locking and finalise the VMA.
 *
 * @map: Mapping state.
 * @vma: Merged or newly allocated VMA for the mmap()'d region.
 */
#ifndef CONFIG_RUST_MMAP_REGION_COMPLETE
static void __mmap_complete(struct mmap_state *map, struct vm_area_struct *vma)
{
	struct mm_struct *mm = map->mm;

	perf_event_mmap(vma);

	/* Unmap any existing mapping in the area. */
	vms_complete_munmap_vmas(&map->vms, &map->mas_detach);

	vm_stat_account(mm, vma->vm_flags, map->pglen);
	if (vma_test(vma, VMA_LOCKED_BIT)) {
		if (!vma_supports_mlock(vma))
			vma_clear_flags_mask(vma, VMA_LOCKED_MASK);
		else
			mm->locked_vm += map->pglen;
	}

	if (vma->vm_file)
		uprobe_mmap(vma);

	/*
	 * New (or expanded) vma always get soft dirty status.
	 * Otherwise user-space soft-dirty page tracker won't
	 * be able to distinguish situation when vma area unmapped,
	 * then new mapped in-place (which must be aimed as
	 * a completely new data area).
	 */
	if (pgtable_supports_soft_dirty())
		vma_set_flags(vma, VMA_SOFTDIRTY_BIT);

	vma_set_page_prot(vma);
}
#endif /* CONFIG_RUST_MMAP_REGION_COMPLETE */

#ifndef CONFIG_RUST_MMAP_REGION_PREPARE
static int call_action_prepare(struct mmap_state *map,
			       struct vm_area_desc *desc)
{
	int err;

	err = mmap_action_prepare(desc);
	if (err)
		return err;

	return 0;
}

/*
 * Invoke the f_op->mmap_prepare() callback for a file-backed mapping that
 * specifies it.
 *
 * This is called prior to any merge attempt, and updates whitelisted fields
 * that are permitted to be updated by the caller.
 *
 * All but user-defined fields will be pre-populated with original values.
 *
 * Returns 0 on success, or an error code otherwise.
 */
static int call_mmap_prepare(struct mmap_state *map,
		struct vm_area_desc *desc)
{
	int err;

	/* Invoke the hook. */
	err = vfs_mmap_prepare(map->file, desc);
	if (err)
		return err;

	err = call_action_prepare(map, desc);
	if (err)
		return err;

	/* Update fields permitted to be changed. */
	map->pgoff = desc->pgoff;
	if (desc->vm_file != map->file) {
		map->file_doesnt_need_get = true;
		map->file = desc->vm_file;
	}
	map->vma_flags = desc->vma_flags;
	map->page_prot = desc->page_prot;
	/* User-defined fields. */
	map->vm_ops = desc->vm_ops;
	map->vm_private_data = desc->private_data;

	return 0;
}
#endif /* CONFIG_RUST_MMAP_REGION_PREPARE */

static void set_vma_user_defined_fields(struct vm_area_struct *vma,
		struct mmap_state *map)
{
	if (map->vm_ops)
		vma->vm_ops = map->vm_ops;
	else	/* Only /dev/zero should do this. */
		vma_set_anonymous(vma);
	vma->vm_private_data = map->vm_private_data;
}

/*
 * Are we guaranteed no driver can change state such as to preclude KSM merging?
 * If so, let's set the KSM mergeable flag early so we don't break VMA merging.
 */
static bool can_set_ksm_flags_early(struct mmap_state *map)
{
	struct file *file = map->file;

	/* Anonymous mappings have no driver which can change them. */
	if (!file)
		return true;

	/*
	 * If .mmap_prepare() is specified, then the driver will have already
	 * manipulated state prior to updating KSM flags. So no need to worry
	 * about mmap callbacks modifying VMA flags after the KSM flag has been
	 * updated here, which could otherwise affect KSM eligibility.
	 */
	if (file->f_op->mmap_prepare)
		return true;

	/* shmem is safe. */
	if (shmem_file(file))
		return true;

	/* Any other .mmap callback is not safe. */
	return false;
}

#ifndef CONFIG_RUST_MMAP_REGION_CREATE
static unsigned long __mmap_region(struct file *file, unsigned long addr,
				   unsigned long len, vma_flags_t vma_flags,
				   unsigned long pgoff, struct list_head *uf)
{
	struct mm_struct *mm = current->mm;
	struct vm_area_struct *vma = NULL;
	const bool have_mmap_prepare = file && file->f_op->mmap_prepare;
	VMA_ITERATOR(vmi, mm, addr);
	const pgoff_t anon_pgoff = addr >> PAGE_SHIFT;
	MMAP_STATE(map, mm, &vmi, addr, len, pgoff, anon_pgoff, vma_flags, file);
	struct vm_area_desc desc = {
		.mm = mm,
		.file = file,
		.action = {
			.type = MMAP_NOTHING, /* Default to no further action. */
		},
		.vm_ops = &vma_dummy_vm_ops,
	};
	bool allocated_new = false;
	int error;

	map.check_ksm_early = can_set_ksm_flags_early(&map);

	error = __mmap_setup(&map, &desc, uf);
	if (error)
		goto abort_munmap;
	if (have_mmap_prepare)
		error = call_mmap_prepare(&map, &desc);
	if (error)
		goto unacct_error;

	if (map.check_ksm_early)
		update_ksm_flags(&map);

	/* Attempt to merge with adjacent VMAs... */
	if (map.prev || map.next) {
		VMG_MMAP_STATE(vmg, &map, /* vma = */ NULL);

		vma = vma_merge_new_range(&vmg);
	}

	/* ...but if we can't, allocate a new VMA. */
	if (!vma) {
		error = __mmap_new_vma(&map, &vma, &desc.action);
		if (error)
			goto unacct_error;
		allocated_new = true;
	}

	if (have_mmap_prepare && allocated_new)
		set_vma_user_defined_fields(vma, &map);

	__mmap_complete(&map, vma);

	if (have_mmap_prepare && allocated_new) {
		error = mmap_action_complete(vma, &desc.action,
					     /*is_compat=*/false);
		if (error)
			return error;
	}

	return addr;

	/* Accounting was done by __mmap_setup(). */
unacct_error:
	if (map.charged)
		vm_unacct_memory(map.charged);
abort_munmap:
	/*
	 * This indicates that .mmap_prepare has set a new file, differing from
	 * desc->vm_file. But since we're aborting the operation, only the
	 * original file will be cleaned up. Ensure we clean up both.
	 */
	if (map.file_doesnt_need_get)
		fput(map.file);
	vms_abort_munmap_vmas(&map.vms, &map.mas_detach);
	return error;
}
#else

struct rust_mmap_create_state {
	struct vma_iterator vmi;
	struct mmap_state map;
	struct vm_area_desc desc;
	struct vm_area_struct *vma;
	struct list_head *uf;
	bool have_mmap_prepare;
#ifdef CONFIG_RUST_MMAP_REGION_FILE
	struct unmap_desc partial_unmap;
#endif
};

#ifdef CONFIG_RUST_MMAP_REGION_SETUP

bool
rust_helper_mmap_setup_find_overlap(struct rust_mmap_create_state *state)
{
	state->map.vms.vma = vma_find(state->map.vmi, state->map.end);
	return state->map.vms.vma;
}

void
rust_helper_mmap_setup_init_unmap(struct rust_mmap_create_state *state)
{
	init_vma_munmap(&state->map.vms, state->map.vmi, state->map.vms.vma,
			state->map.addr, state->map.end, state->uf,
			/* unlock = */ false);
}

void
rust_helper_mmap_setup_init_detach(struct rust_mmap_create_state *state)
{
	mt_init_flags(&state->map.mt_detach,
		      state->map.vmi->mas.tree->ma_flags & MT_FLAGS_LOCK_MASK);
	mt_on_stack(state->map.mt_detach);
	mas_init(&state->map.mas_detach, &state->map.mt_detach, /* addr = */ 0);
}

int
rust_helper_mmap_setup_gather(struct rust_mmap_create_state *state)
{
	return vms_gather_munmap_vmas(&state->map.vms,
				      &state->map.mas_detach);
}

void
rust_helper_mmap_setup_clear_unmap_pages(struct rust_mmap_create_state *state)
{
	state->map.vms.nr_pages = 0;
}

void
rust_helper_mmap_setup_adopt_unmap_neighbors(struct rust_mmap_create_state *s)
{
	s->map.next = s->map.vms.next;
	s->map.prev = s->map.vms.prev;
}

void
rust_helper_mmap_setup_select_adjacent(struct rust_mmap_create_state *state)
{
	state->map.next = vma_iter_next_rewind(state->map.vmi,
					       &state->map.prev);
}

bool
rust_helper_mmap_setup_may_expand(struct rust_mmap_create_state *state)
{
	return may_expand_vm(state->map.mm, &state->map.vma_flags,
			     state->map.pglen - state->map.vms.nr_pages);
}

bool
rust_helper_mmap_setup_accountable(struct rust_mmap_create_state *state)
{
	return accountable_mapping(&state->map);
}

unsigned long
rust_helper_mmap_setup_uncharged(struct rust_mmap_create_state *state)
{
	return state->map.pglen - state->map.vms.nr_accounted;
}

int
rust_helper_mmap_setup_charge(struct rust_mmap_create_state *state,
			      unsigned long pages)
{
	return security_vm_enough_memory_mm(state->map.mm, pages);
}

void
rust_helper_mmap_setup_commit_accounting(struct rust_mmap_create_state *state)
{
	state->map.charged = state->map.pglen;
	state->map.vms.nr_accounted = 0;
	vma_flags_set(&state->map.vma_flags, VMA_ACCOUNT_BIT);
}

void
rust_helper_mmap_setup_clean_area(struct rust_mmap_create_state *state)
{
	vms_clean_up_area(&state->map.vms, &state->map.mas_detach);
}

void
rust_helper_mmap_setup_sync_desc(struct rust_mmap_create_state *state)
{
	set_desc_from_map(&state->desc, &state->map);
}

#endif /* CONFIG_RUST_MMAP_REGION_SETUP */

#ifdef CONFIG_RUST_MMAP_REGION_NEW_VMA

bool
rust_helper_mmap_new_vma_is_anon(struct rust_mmap_create_state *state)
{
	return !state->map.file &&
		!vma_flags_test(&state->map.vma_flags, VMA_SHARED_BIT);
}

struct vm_area_struct *
rust_helper_mmap_new_vma_alloc(struct rust_mmap_create_state *state)
{
	state->vma = vm_area_alloc(state->map.mm);
	return state->vma;
}

void
rust_helper_mmap_new_vma_init(struct rust_mmap_create_state *state,
			      bool is_anon)
{
	struct vm_area_struct *vma = state->vma;

	vma_iter_config(state->map.vmi, state->map.addr, state->map.end);
	if (is_anon)
		vma_set_anonymous(vma);
	vma_set_range(vma, state->map.addr, state->map.end, state->map.pgoff,
		      state->map.anon_pgoff);
	vma->flags = state->map.vma_flags;
	vma->vm_page_prot = state->map.page_prot;
}

int
rust_helper_mmap_new_vma_prealloc(struct rust_mmap_create_state *state)
{
	return vma_iter_prealloc(state->map.vmi, state->vma);
}

bool
rust_helper_mmap_new_vma_has_file(struct rust_mmap_create_state *state)
{
	return state->map.file;
}

int
rust_helper_mmap_new_vma_map_file(struct rust_mmap_create_state *state)
{
#ifdef CONFIG_RUST_MMAP_REGION_FILE
	return rust_mmap_region_file(state);
#else
	return __mmap_new_file_vma(&state->map, state->vma);
#endif
}

int
rust_helper_mmap_new_vma_setup_shmem(struct rust_mmap_create_state *state)
{
	return shmem_zero_setup(state->vma);
}

void
rust_helper_mmap_new_vma_update_ksm(struct rust_mmap_create_state *state)
{
	update_ksm_flags(&state->map);
	state->vma->flags = state->map.vma_flags;
}

void
rust_helper_mmap_new_vma_arch_validate(struct rust_mmap_create_state *s)
{
#ifdef CONFIG_SPARC64
	/* TODO: Fix SPARC ADI! */
	WARN_ON_ONCE(!arch_validate_flags(s->map.vm_flags));
#endif
}

void
rust_helper_mmap_new_vma_install(struct rust_mmap_create_state *state)
{
	struct vm_area_struct *vma = state->vma;

	vma_start_write(vma);
	vma_iter_store_new(state->map.vmi, vma);
	state->map.mm->map_count++;
	vma_link_file(vma, state->desc.action.hide_from_rmap_until_complete);
}

bool
rust_helper_mmap_new_vma_is_anonymous(struct rust_mmap_create_state *state)
{
	return vma_is_anonymous(state->vma);
}

void
rust_helper_mmap_new_vma_enter_khugepaged(struct rust_mmap_create_state *s)
{
	khugepaged_enter_vma(s->vma, s->map.vm_flags);
}

void
rust_helper_mmap_new_vma_free_iter(struct rust_mmap_create_state *state)
{
	vma_iter_free(state->map.vmi);
}

void
rust_helper_mmap_new_vma_free(struct rust_mmap_create_state *state)
{
	vm_area_free(state->vma);
	state->vma = NULL;
}

#endif /* CONFIG_RUST_MMAP_REGION_NEW_VMA */

#ifdef CONFIG_RUST_MMAP_REGION_FILE

bool
rust_helper_mmap_file_needs_get(struct rust_mmap_create_state *state)
{
	return !state->map.file_doesnt_need_get;
}

void
rust_helper_mmap_file_set(struct rust_mmap_create_state *state)
{
	state->vma->vm_file = state->map.file;
}

void
rust_helper_mmap_file_get(struct rust_mmap_create_state *state)
{
	get_file(state->map.file);
}

bool
rust_helper_mmap_file_has_callback(struct rust_mmap_create_state *state)
{
	return state->map.file->f_op->mmap;
}

int
rust_helper_mmap_file_map(struct rust_mmap_create_state *state)
{
	return mmap_file(state->vma->vm_file, state->vma);
}

void
rust_helper_mmap_file_put(struct rust_mmap_create_state *state)
{
	fput(state->vma->vm_file);
	state->vma->vm_file = NULL;
}

void
rust_helper_mmap_file_prepare_unmap(struct rust_mmap_create_state *state)
{
	struct vm_area_struct *vma = state->vma;

	UNMAP_STATE(unmap, state->map.vmi, vma, vma->vm_start, vma->vm_end,
		    state->map.prev, state->map.next);

	state->partial_unmap = unmap;
}

void
rust_helper_mmap_file_unmap_partial(struct rust_mmap_create_state *state)
{
	vma_iter_set(state->map.vmi, state->vma->vm_end);
	unmap_region(&state->partial_unmap);
}

bool
rust_helper_mmap_file_address_changed(struct rust_mmap_create_state *state)
{
	return state->map.addr != state->vma->vm_start;
}

bool
rust_helper_mmap_file_adds_write(struct rust_mmap_create_state *s)
{
	return !vma_flags_same_pair(&s->map.vma_flags, &s->vma->flags) &&
		!vma_flags_test(&s->map.vma_flags, VMA_MAYWRITE_BIT) &&
		vma_test(s->vma, VMA_MAYWRITE_BIT);
}

void
rust_helper_mmap_file_warn_addr(struct rust_mmap_create_state *s)
{
	WARN_ON_ONCE(s->map.addr != s->vma->vm_start);
}

void
rust_helper_mmap_file_warn_write(struct rust_mmap_create_state *s)
{
	VM_WARN_ON_ONCE(!vma_flags_same_pair(&s->map.vma_flags,
					     &s->vma->flags) &&
			!vma_flags_test(&s->map.vma_flags,
					VMA_MAYWRITE_BIT) &&
			vma_test(s->vma, VMA_MAYWRITE_BIT));
}

void
rust_helper_mmap_file_sync_state(struct rust_mmap_create_state *state)
{
	state->map.file = state->vma->vm_file;
	state->map.vma_flags = state->vma->flags;
}

#endif /* CONFIG_RUST_MMAP_REGION_FILE */

#ifdef CONFIG_RUST_MMAP_REGION_COMPLETE

void
rust_helper_mmap_complete_perf_event(struct rust_mmap_create_state *state)
{
	perf_event_mmap(state->vma);
}

void
rust_helper_mmap_complete_unmap_overlap(struct rust_mmap_create_state *state)
{
	vms_complete_munmap_vmas(&state->map.vms, &state->map.mas_detach);
}

void
rust_helper_mmap_complete_account_stats(struct rust_mmap_create_state *state)
{
	vm_stat_account(state->map.mm, state->vma->vm_flags, state->map.pglen);
}

bool
rust_helper_mmap_complete_is_locked(struct rust_mmap_create_state *state)
{
	return vma_test(state->vma, VMA_LOCKED_BIT);
}

bool
rust_helper_mmap_complete_supports_mlock(struct rust_mmap_create_state *state)
{
	return vma_supports_mlock(state->vma);
}

void
rust_helper_mmap_complete_account_locked(struct rust_mmap_create_state *state)
{
	state->map.mm->locked_vm += state->map.pglen;
}

void
rust_helper_mmap_complete_clear_locked(struct rust_mmap_create_state *state)
{
	vma_clear_flags_mask(state->vma, VMA_LOCKED_MASK);
}

bool
rust_helper_mmap_complete_has_file(struct rust_mmap_create_state *state)
{
	return state->vma->vm_file;
}

void
rust_helper_mmap_complete_uprobe(struct rust_mmap_create_state *state)
{
	uprobe_mmap(state->vma);
}

bool
rust_helper_mmap_complete_supports_soft_dirty(void)
{
	return pgtable_supports_soft_dirty();
}

void
rust_helper_mmap_complete_set_soft_dirty(struct rust_mmap_create_state *state)
{
	vma_set_flags(state->vma, VMA_SOFTDIRTY_BIT);
}

void
rust_helper_mmap_complete_set_page_prot(struct rust_mmap_create_state *state)
{
	vma_set_page_prot(state->vma);
}

#endif /* CONFIG_RUST_MMAP_REGION_COMPLETE */

static unsigned long __mmap_region(struct file *file, unsigned long addr,
				   unsigned long len, vma_flags_t vma_flags,
				   unsigned long pgoff, struct list_head *uf)
{
	struct mm_struct *mm = current->mm;
	struct rust_mmap_create_state state = {
		.vma = NULL,
		.uf = uf,
		.have_mmap_prepare = file && file->f_op->mmap_prepare,
	};

	vma_iter_init(&state.vmi, mm, addr);
	state.map = (struct mmap_state) {
		.mm = mm,
		.vmi = &state.vmi,
		.addr = addr,
		.end = addr + len,
		.pgoff = pgoff,
		.anon_pgoff = addr >> PAGE_SHIFT,
		.pglen = PHYS_PFN(len),
		.vma_flags = vma_flags,
		.file = file,
		.page_prot = vma_flags_to_page_prot(vma_flags),
	};
	state.desc = (struct vm_area_desc) {
		.mm = mm,
		.file = file,
		.action = {
			.type = MMAP_NOTHING,
		},
		.vm_ops = &vma_dummy_vm_ops,
	};
	state.map.check_ksm_early = can_set_ksm_flags_early(&state.map);

	return rust_mmap_region_create(&state);
}

int
rust_helper_mmap_create_setup(struct rust_mmap_create_state *state)
{
#ifdef CONFIG_RUST_MMAP_REGION_SETUP
	return rust_mmap_region_setup(state);
#else
	return __mmap_setup(&state->map, &state->desc, state->uf);
#endif
}

bool
rust_helper_mmap_create_have_prepare(struct rust_mmap_create_state *state)
{
	return state->have_mmap_prepare;
}

int
rust_helper_mmap_create_prepare(struct rust_mmap_create_state *state)
{
#ifdef CONFIG_RUST_MMAP_REGION_PREPARE
	return rust_mmap_region_prepare(state);
#else
	return call_mmap_prepare(&state->map, &state->desc);
#endif
}

bool
rust_helper_mmap_create_check_ksm_early(struct rust_mmap_create_state *state)
{
	return state->map.check_ksm_early;
}

void
rust_helper_mmap_create_update_ksm_flags(struct rust_mmap_create_state *state)
{
	update_ksm_flags(&state->map);
}

bool
rust_helper_mmap_create_has_adjacent(struct rust_mmap_create_state *state)
{
	return state->map.prev || state->map.next;
}

void
rust_helper_mmap_create_try_merge(struct rust_mmap_create_state *state)
{
	VMG_MMAP_STATE(vmg, &state->map, NULL);

	state->vma = vma_merge_new_range(&vmg);
}

bool
rust_helper_mmap_create_has_vma(struct rust_mmap_create_state *state)
{
	return state->vma;
}

int
rust_helper_mmap_create_new_vma(struct rust_mmap_create_state *state)
{
#ifdef CONFIG_RUST_MMAP_REGION_NEW_VMA
	return rust_mmap_region_new_vma(state);
#else
	return __mmap_new_vma(&state->map, &state->vma, &state->desc.action);
#endif
}

void
rust_helper_mmap_create_set_user_fields(struct rust_mmap_create_state *state)
{
	set_vma_user_defined_fields(state->vma, &state->map);
}

void
rust_helper_mmap_create_complete(struct rust_mmap_create_state *state)
{
#ifdef CONFIG_RUST_MMAP_REGION_COMPLETE
	rust_mmap_region_complete(state);
#else
	__mmap_complete(&state->map, state->vma);
#endif
}

int
rust_helper_mmap_create_action_complete(struct rust_mmap_create_state *state)
{
	return mmap_action_complete(state->vma, &state->desc.action,
				    /*is_compat=*/false);
}

bool
rust_helper_mmap_create_charged(struct rust_mmap_create_state *state)
{
	return state->map.charged != 0;
}

void
rust_helper_mmap_create_unaccount(struct rust_mmap_create_state *state)
{
	vm_unacct_memory(state->map.charged);
}

bool
rust_helper_mmap_create_file_changed(struct rust_mmap_create_state *state)
{
	return state->map.file_doesnt_need_get;
}

void
rust_helper_mmap_create_put_changed_file(struct rust_mmap_create_state *state)
{
	fput(state->map.file);
}

void
rust_helper_mmap_create_abort_munmap(struct rust_mmap_create_state *state)
{
	vms_abort_munmap_vmas(&state->map.vms, &state->map.mas_detach);
}

unsigned long
rust_helper_mmap_create_addr(struct rust_mmap_create_state *state)
{
	return state->map.addr;
}

#endif /* CONFIG_RUST_MMAP_REGION_CREATE */

#ifdef CONFIG_RUST_MMAP_REGION_PREPARE

int
rust_helper_mmap_prepare_call_file(struct rust_mmap_create_state *state)
{
	return vfs_mmap_prepare(state->map.file, &state->desc);
}

int
rust_helper_mmap_prepare_call_action(struct rust_mmap_create_state *state)
{
	return mmap_action_prepare(&state->desc);
}

bool
rust_helper_mmap_prepare_file_changed(struct rust_mmap_create_state *state)
{
	return state->desc.vm_file != state->map.file;
}

void
rust_helper_mmap_prepare_adopt_file(struct rust_mmap_create_state *state)
{
	state->map.file_doesnt_need_get = true;
	state->map.file = state->desc.vm_file;
}

void
rust_helper_mmap_prepare_sync_fields(struct rust_mmap_create_state *state)
{
	state->map.pgoff = state->desc.pgoff;
	state->map.vma_flags = state->desc.vma_flags;
	state->map.page_prot = state->desc.page_prot;
	state->map.vm_ops = state->desc.vm_ops;
	state->map.vm_private_data = state->desc.private_data;
}

#endif /* CONFIG_RUST_MMAP_REGION_PREPARE */

/**
 * mmap_region() - Actually perform the userland mapping of a VMA into
 * current->mm with known, aligned and overflow-checked @addr and @len, and
 * correctly determined VMA flags @vm_flags and page offset @pgoff.
 *
 * This is an internal memory management function, and should not be used
 * directly.
 *
 * The caller must write-lock current->mm->mmap_lock.
 *
 * @file: If a file-backed mapping, a pointer to the struct file describing the
 * file to be mapped, otherwise NULL.
 * @addr: The page-aligned address at which to perform the mapping.
 * @len: The page-aligned, non-zero, length of the mapping.
 * @vma_flags: The VMA flags which should be applied to the mapping.
 * @pgoff: If @file is specified, the page offset into the file, if not then
 * the virtual page offset in memory of the anonymous mapping.
 * @uf: Optionally, a pointer to a list head used for tracking userfaultfd unmap
 * events.
 *
 * Returns: Either an error, or the address at which the requested mapping has
 * been performed.
 */
#ifndef CONFIG_RUST_MMAP_REGION
unsigned long mmap_region(struct file *file, unsigned long addr,
			  unsigned long len, vma_flags_t vma_flags,
			  unsigned long pgoff, struct list_head *uf)
{
	unsigned long ret;
	bool writable_file_mapping = false;

	mmap_assert_write_locked(current->mm);

	/* Check to see if MDWE is applicable. */
	if (map_deny_write_exec(&vma_flags, &vma_flags))
		return -EACCES;

	/* Allow architectures to sanity-check the vm_flags. */
	if (!arch_validate_flags(vma_flags_to_legacy(vma_flags)))
		return -EINVAL;

	/* Map writable and ensure this isn't a sealed memfd. */
	if (file && is_shared_maywrite(&vma_flags)) {
		int error = mapping_map_writable(file->f_mapping);

		if (error)
			return error;
		writable_file_mapping = true;
	}

	ret = __mmap_region(file, addr, len, vma_flags, pgoff, uf);

	/* Clear our write mapping regardless of error. */
	if (writable_file_mapping)
		mapping_unmap_writable(file->f_mapping);

	validate_mm(current->mm);
	return ret;
}
#else

struct mm_struct *rust_helper_mmap_region_current_mm(void)
{
	return current->mm;
}

void
rust_helper_mmap_region_assert_write_locked(struct rust_mmap_region_state *state)
{
	mmap_assert_write_locked(state->mm);
}

bool
rust_helper_mmap_region_deny_write_exec(struct rust_mmap_region_state *state)
{
	return map_deny_write_exec(&state->vma_flags, &state->vma_flags);
}

bool rust_helper_mmap_region_arch_valid(struct rust_mmap_region_state *state)
{
	return arch_validate_flags(vma_flags_to_legacy(state->vma_flags));
}

bool
rust_helper_mmap_region_shared_maywrite(struct rust_mmap_region_state *state)
{
	return state->file && is_shared_maywrite(&state->vma_flags);
}

int
rust_helper_mmap_region_map_writable(struct rust_mmap_region_state *state)
{
	return mapping_map_writable(state->file->f_mapping);
}

void
rust_helper_mmap_region_unmap_writable(struct rust_mmap_region_state *state)
{
	mapping_unmap_writable(state->file->f_mapping);
}

void rust_helper_mmap_region_create(struct rust_mmap_region_state *state)
{
	state->ret = __mmap_region(state->file, state->addr, state->len,
				   state->vma_flags, state->pgoff, state->uf);
}

unsigned long
rust_helper_mmap_region_ret(struct rust_mmap_region_state *state)
{
	return state->ret;
}

void
rust_helper_mmap_region_validate_mm(struct rust_mmap_region_state *state)
{
	validate_mm(state->mm);
}

#endif /* CONFIG_RUST_MMAP_REGION */

/**
 * do_brk_flags() - Increase the brk vma if the flags match.
 * @vmi: The vma iterator
 * @addr: The start address
 * @len: The length of the increase
 * @vma: The vma,
 * @vma_flags: The VMA Flags
 *
 * Extend the brk VMA from addr to addr + len.  If the VMA is NULL or the flags
 * do not match then create a new anonymous VMA.  Eventually we may be able to
 * do some brk-specific accounting here.
 *
 * Returns: %0 on success, or otherwise an error.
 */
int do_brk_flags(struct vma_iterator *vmi, struct vm_area_struct *vma,
		 unsigned long addr, unsigned long len, vma_flags_t vma_flags)
{
	struct mm_struct *mm = current->mm;
	const pgoff_t pgoff = addr >> PAGE_SHIFT;

	/*
	 * Check against address space limits by the changed size
	 * Note: This happens *after* clearing old mappings in some code paths.
	 */
	vma_flags_set_mask(&vma_flags, VMA_DATA_DEFAULT_FLAGS);
	vma_flags_set(&vma_flags, VMA_ACCOUNT_BIT);
	vma_flags_set_mask(&vma_flags, mm->def_vma_flags);

	vma_flags = ksm_vma_flags(mm, NULL, vma_flags);
	if (!may_expand_vm(mm, &vma_flags, len >> PAGE_SHIFT))
		return -ENOMEM;

	if (mm->map_count > get_sysctl_max_map_count())
		return -ENOMEM;

	if (security_vm_enough_memory_mm(mm, len >> PAGE_SHIFT))
		return -ENOMEM;

	/*
	 * Expand the existing vma if possible; Note that singular lists do not
	 * occur after forking, so the expand will only happen on new VMAs.
	 */
	if (vma && vma->vm_end == addr) {
		VMG_STATE(vmg, mm, vmi, addr, addr + len, vma_flags, pgoff, pgoff);

		vmg.prev = vma;
		/* vmi is positioned at prev, which this mode expects. */
		vmg.just_expand = true;

		if (vma_merge_new_range(&vmg))
			goto out;
		else if (vmg_nomem(&vmg))
			goto unacct_fail;
	}

	if (vma)
		vma_iter_next_range(vmi);
	/* create a vma struct for an anonymous mapping */
	vma = vm_area_alloc(mm);
	if (!vma)
		goto unacct_fail;

	vma_set_anonymous(vma);
	vma_set_range(vma, addr, addr + len, pgoff, pgoff);
	vma->flags = vma_flags;
	vma->vm_page_prot = vm_get_page_prot(vma_flags_to_legacy(vma_flags));
	vma_start_write(vma);
	if (vma_iter_store_gfp(vmi, vma, GFP_KERNEL))
		goto mas_store_fail;

	mm->map_count++;
	validate_mm(mm);
out:
	perf_event_mmap(vma);
	mm->total_vm += len >> PAGE_SHIFT;
	mm->data_vm += len >> PAGE_SHIFT;
	if (vma_flags_test(&vma_flags, VMA_LOCKED_BIT))
		mm->locked_vm += (len >> PAGE_SHIFT);
	if (pgtable_supports_soft_dirty())
		vma_set_flags(vma, VMA_SOFTDIRTY_BIT);
	return 0;

mas_store_fail:
	vm_area_free(vma);
unacct_fail:
	vm_unacct_memory(len >> PAGE_SHIFT);
	return -ENOMEM;
}

/**
 * unmapped_area() - Find an area between the low_limit and the high_limit with
 * the correct alignment and offset, all from @info. Note: current->mm is used
 * for the search.
 *
 * @info: The unmapped area information including the range [low_limit -
 * high_limit), the alignment offset and mask.
 *
 * Return: A memory address or -ENOMEM.
 */
unsigned long unmapped_area(struct vm_unmapped_area_info *info)
{
	unsigned long length, gap;
	unsigned long low_limit, high_limit;
	struct vm_area_struct *tmp;
	VMA_ITERATOR(vmi, current->mm, 0);

	/* Adjust search length to account for worst case alignment overhead */
	length = info->length + info->align_mask + info->start_gap;
	if (length < info->length)
		return -ENOMEM;

	low_limit = info->low_limit;
	if (low_limit < mmap_min_addr)
		low_limit = mmap_min_addr;
	high_limit = info->high_limit;
retry:
	if (vma_iter_area_lowest(&vmi, low_limit, high_limit, length))
		return -ENOMEM;

	/*
	 * Adjust for the gap first so it doesn't interfere with the later
	 * alignment. The first step is the minimum needed to fulfill the start
	 * gap, the next step is the minimum to align that. It is the minimum
	 * needed to fulfill both.
	 */
	gap = vma_iter_addr(&vmi) + info->start_gap;
	gap += (info->align_offset - gap) & info->align_mask;
	tmp = vma_next(&vmi);
	/* Avoid prev check if possible */
	if (tmp && vma_test_any_mask(tmp, VMA_STARTGAP_FLAGS)) {
		if (vm_start_gap(tmp) < gap + length - 1) {
			low_limit = tmp->vm_end;
			vma_iter_reset(&vmi);
			goto retry;
		}
	} else {
		tmp = vma_prev(&vmi);
		if (tmp && vm_end_gap(tmp) > gap) {
			low_limit = vm_end_gap(tmp);
			vma_iter_reset(&vmi);
			goto retry;
		}
	}

	return gap;
}

/**
 * unmapped_area_topdown() - Find an area between the low_limit and the
 * high_limit with the correct alignment and offset at the highest available
 * address, all from @info. Note: current->mm is used for the search.
 *
 * @info: The unmapped area information including the range [low_limit -
 * high_limit), the alignment offset and mask.
 *
 * Return: A memory address or -ENOMEM.
 */
unsigned long unmapped_area_topdown(struct vm_unmapped_area_info *info)
{
	unsigned long length, gap, gap_end;
	unsigned long low_limit, high_limit;
	struct vm_area_struct *tmp;
	VMA_ITERATOR(vmi, current->mm, 0);

	/* Adjust search length to account for worst case alignment overhead */
	length = info->length + info->align_mask + info->start_gap;
	if (length < info->length)
		return -ENOMEM;

	low_limit = info->low_limit;
	if (low_limit < mmap_min_addr)
		low_limit = mmap_min_addr;
	high_limit = info->high_limit;
retry:
	if (vma_iter_area_highest(&vmi, low_limit, high_limit, length))
		return -ENOMEM;

	gap = vma_iter_end(&vmi) - info->length;
	gap -= (gap - info->align_offset) & info->align_mask;
	gap_end = vma_iter_end(&vmi);
	tmp = vma_next(&vmi);
	 /* Avoid prev check if possible */
	if (tmp && vma_test_any_mask(tmp, VMA_STARTGAP_FLAGS)) {
		if (vm_start_gap(tmp) < gap_end) {
			high_limit = vm_start_gap(tmp);
			vma_iter_reset(&vmi);
			goto retry;
		}
	} else {
		tmp = vma_prev(&vmi);
		if (tmp && vm_end_gap(tmp) > gap) {
			high_limit = tmp->vm_start;
			vma_iter_reset(&vmi);
			goto retry;
		}
	}

	return gap;
}

/*
 * Verify that the stack growth is acceptable and
 * update accounting. This is shared with both the
 * grow-up and grow-down cases.
 */
static int acct_stack_growth(struct vm_area_struct *vma,
			     unsigned long size, unsigned long grow)
{
	struct mm_struct *mm = vma->vm_mm;
	unsigned long new_start;

	/* address space limit tests */
	if (!may_expand_vm(mm, &vma->flags, grow))
		return -ENOMEM;

	/* Stack limit test */
	if (size > rlimit(RLIMIT_STACK))
		return -ENOMEM;

	/* mlock limit tests */
	if (!mlock_future_ok(mm, vma_test(vma, VMA_LOCKED_BIT),
			     grow << PAGE_SHIFT))
		return -ENOMEM;

	/* Check to ensure the stack will not grow into a hugetlb-only region */
	new_start = vma->vm_end - size;
#ifdef CONFIG_STACK_GROWSUP
	if (vma_test(vma, VMA_GROWSUP_BIT))
		new_start = vma->vm_start;
#endif
	if (is_hugepage_only_range(vma->vm_mm, new_start, size))
		return -EFAULT;

	/*
	 * Overcommit..  This must be the final test, as it will
	 * update security statistics.
	 */
	if (security_vm_enough_memory_mm(mm, grow))
		return -ENOMEM;

	return 0;
}

#ifdef CONFIG_STACK_GROWSUP
/*
 * PA-RISC uses this for its stack.
 * vma is the last one with address > vma->vm_end.  Have to extend vma.
 */
int expand_upwards(struct vm_area_struct *vma, unsigned long address)
{
	struct mm_struct *mm = vma->vm_mm;
	struct vm_area_struct *next;
	unsigned long gap_addr;
	int error = 0;
	VMA_ITERATOR(vmi, mm, vma->vm_start);

	if (!vma_test(vma, VMA_GROWSUP_BIT))
		return -EFAULT;

	mmap_assert_write_locked(mm);

	/* Guard against exceeding limits of the address space. */
	address &= PAGE_MASK;
	if (address >= (TASK_SIZE & PAGE_MASK))
		return -ENOMEM;
	address += PAGE_SIZE;

	/* Enforce stack_guard_gap */
	gap_addr = address + stack_guard_gap;

	/* Guard against overflow */
	if (gap_addr < address || gap_addr > TASK_SIZE)
		gap_addr = TASK_SIZE;

	next = find_vma_intersection(mm, vma->vm_end, gap_addr);
	if (next && vma_is_accessible(next)) {
		if (!vma_test(next, VMA_GROWSUP_BIT))
			return -ENOMEM;
		/* Check that both stack segments have the same anon_vma? */
	}

	if (next)
		vma_iter_prev_range_limit(&vmi, address);

	vma_iter_config(&vmi, vma->vm_start, address);
	if (vma_iter_prealloc(&vmi, vma))
		return -ENOMEM;

	/* We must make sure the anon_vma is allocated. */
	if (unlikely(anon_vma_prepare(vma))) {
		vma_iter_free(&vmi);
		return -ENOMEM;
	}

	/* Lock the VMA before expanding to prevent concurrent page faults */
	vma_start_write(vma);
	/* We update the anon VMA tree. */
	anon_vma_lock_write(vma->anon_vma);

	/* Somebody else might have raced and expanded it already */
	if (address > vma->vm_end) {
		const unsigned long size = address - vma->vm_start;
		const unsigned long grow = (address - vma->vm_end) >> PAGE_SHIFT;
		const pgoff_t pgoff = vma_start_pgoff(vma);

		error = -ENOMEM;
		if (pgoff + (size >> PAGE_SHIFT) >= pgoff) {
			error = acct_stack_growth(vma, size, grow);
			if (!error) {
				if (vma_test(vma, VMA_LOCKED_BIT))
					mm->locked_vm += grow;
				vm_stat_account(mm, vma->vm_flags, grow);
				anon_rmap_tree_pre_update_vma(vma);
				vma->vm_end = address;
				/* Overwrite old entry in mtree. */
				vma_iter_store_overwrite(&vmi, vma);
				anon_rmap_tree_post_update_vma(vma);

				perf_event_mmap(vma);
			}
		}
	}
	anon_vma_unlock_write(vma->anon_vma);
	vma_iter_free(&vmi);
	validate_mm(mm);
	return error;
}
#endif /* CONFIG_STACK_GROWSUP */

/*
 * vma is the first one with address < vma->vm_start.  Have to extend vma.
 * mmap_lock held for writing.
 */
int expand_downwards(struct vm_area_struct *vma, unsigned long address)
{
	struct mm_struct *mm = vma->vm_mm;
	struct vm_area_struct *prev;
	int error = 0;
	VMA_ITERATOR(vmi, mm, vma->vm_start);

	if (!vma_test(vma, VMA_GROWSDOWN_BIT))
		return -EFAULT;

	mmap_assert_write_locked(mm);

	address &= PAGE_MASK;
	if (address < mmap_min_addr || address < FIRST_USER_ADDRESS)
		return -EPERM;

	/* Enforce stack_guard_gap */
	prev = vma_prev(&vmi);
	/* Check that both stack segments have the same anon_vma? */
	if (prev) {
		if (!vma_test(prev, VMA_GROWSDOWN_BIT) &&
		    vma_is_accessible(prev) &&
		    (address - prev->vm_end < stack_guard_gap))
			return -ENOMEM;
	}

	if (prev)
		vma_iter_next_range_limit(&vmi, vma->vm_start);

	vma_iter_config(&vmi, address, vma->vm_end);
	if (vma_iter_prealloc(&vmi, vma))
		return -ENOMEM;

	/* We must make sure the anon_vma is allocated. */
	if (unlikely(anon_vma_prepare(vma))) {
		vma_iter_free(&vmi);
		return -ENOMEM;
	}

	/* Lock the VMA before expanding to prevent concurrent page faults */
	vma_start_write(vma);
	/* We update the anon VMA tree. */
	anon_vma_lock_write(vma->anon_vma);

	/* Somebody else might have raced and expanded it already */
	if (address < vma->vm_start) {
		const unsigned long size = vma->vm_end - address;
		const unsigned long grow = (vma->vm_start - address) >> PAGE_SHIFT;

		error = -ENOMEM;
		if (grow <= vma_start_pgoff(vma)) {
			error = acct_stack_growth(vma, size, grow);
			if (!error) {
				if (vma_test(vma, VMA_LOCKED_BIT))
					mm->locked_vm += grow;
				vm_stat_account(mm, vma->vm_flags, grow);
				anon_rmap_tree_pre_update_vma(vma);
				vma->vm_start = address;
				vma_sub_pgoff(vma, grow);
				/* Overwrite old entry in mtree. */
				vma_iter_store_overwrite(&vmi, vma);
				anon_rmap_tree_post_update_vma(vma);

				perf_event_mmap(vma);
			}
		}
	}
	anon_vma_unlock_write(vma->anon_vma);
	vma_iter_free(&vmi);
	validate_mm(mm);
	return error;
}

#ifndef CONFIG_RUST_VMA_UNMAP
int __vm_munmap(unsigned long start, size_t len, bool unlock)
{
	int ret;
	struct mm_struct *mm = current->mm;
	LIST_HEAD(uf);
	VMA_ITERATOR(vmi, mm, start);

	if (mmap_write_lock_killable(mm))
		return -EINTR;

	ret = do_vmi_munmap(&vmi, mm, start, len, &uf, unlock);
	if (ret || !unlock)
		mmap_write_unlock(mm);

	userfaultfd_unmap_complete(mm, &uf);
	return ret;
}
#endif /* !CONFIG_RUST_VMA_UNMAP */

/*
 * Insert vm structure into process list sorted by address
 * and into the inode's i_mmap tree if file-backed.
 */
int insert_vm_struct(struct mm_struct *mm, struct vm_area_struct *vma)
{
	unsigned long charged = vma_pages(vma);

	if (find_vma_intersection(mm, vma->vm_start, vma->vm_end))
		return -ENOMEM;

	if (vma_test(vma, VMA_ACCOUNT_BIT) &&
	     security_vm_enough_memory_mm(mm, charged))
		return -ENOMEM;

	/*
	 * The vm_pgoff of a purely anonymous vma should be irrelevant
	 * until its first write fault, when page's anon_vma and index
	 * are set.  But now set the vm_pgoff it will almost certainly
	 * end up with (unless mremap moves it elsewhere before that
	 * first wfault), so /proc/pid/maps tells a consistent story.
	 *
	 * By setting it to reflect the virtual start address of the
	 * vma, merges and splits can happen in a seamless way, just
	 * using the existing file pgoff checks and manipulations.
	 * Similarly in do_mmap and in do_brk_flags.
	 */
	if (vma_is_anonymous(vma)) {
		WARN_ON_ONCE(vma->anon_vma);
		vma_set_pgoff(vma, vma->vm_start >> PAGE_SHIFT);
	}
	vma_set_anon_pgoff(vma, vma->vm_start >> PAGE_SHIFT);

	if (vma_link(mm, vma)) {
		if (vma_test(vma, VMA_ACCOUNT_BIT))
			vm_unacct_memory(charged);
		return -ENOMEM;
	}

	return 0;
}

/**
 * vma_mmu_pagesize - Default MMU page size granularity for this VMA.
 * @vma: The user mapping.
 *
 * In the common case, the default page size used by the MMU matches the
 * default page size used by the kernel (see vma_kernel_pagesize()). On
 * architectures where it differs, an architecture-specific 'strong' version
 * of this symbol is required.
 *
 * The default MMU page size is not affected by Transparent Huge Pages
 * being in effect, or any usage of larger MMU page sizes (either through
 * architectural huge-page mappings or other explicit/implicit coalescing of
 * virtual ranges performed by the MMU).
 *
 * Return: The default MMU page size granularity for this VMA.
 */
__weak unsigned long vma_mmu_pagesize(struct vm_area_struct *vma)
{
	return vma_kernel_pagesize(vma);
}

struct vm_area_struct *__install_special_mapping(
	struct mm_struct *mm,
	unsigned long addr, unsigned long len,
	vm_flags_t vm_flags, void *priv,
	const struct vm_operations_struct *ops)
{
	vma_flags_t vma_flags = legacy_to_vma_flags(vm_flags);
	struct vm_area_struct *vma;
	int ret;

	vma = vm_area_alloc(mm);
	if (unlikely(!vma))
		return ERR_PTR(-ENOMEM);

	vma_flags_set_mask(&vma_flags, mm->def_vma_flags);
	vma_flags_set(&vma_flags, VMA_DONTEXPAND_BIT);
	if (pgtable_supports_soft_dirty())
		vma_flags_set(&vma_flags, VMA_SOFTDIRTY_BIT);
	vma_flags_clear_mask(&vma_flags, VMA_LOCKED_MASK);
	vma->flags = vma_flags;
	vma->vm_page_prot = vma_get_page_prot(vma);

	vma->vm_ops = ops;
	vma->vm_private_data = priv;
	vma_set_range(vma, addr, addr + len, 0, addr >> PAGE_SHIFT);

	ret = insert_vm_struct(mm, vma);
	if (ret)
		goto out;

	vm_stat_account(mm, vma->vm_flags, len >> PAGE_SHIFT);

	perf_event_mmap(vma);

	return vma;

out:
	vm_area_free(vma);
	return ERR_PTR(ret);
}
