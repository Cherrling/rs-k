/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MEMBLOCK_RESERVATION_STATE_RUST_H
#define _LINUX_MEMBLOCK_RESERVATION_STATE_RUST_H

#include <linux/memblock.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_MEMBLOCK_RESERVATION_STATE
int __init_memblock rust_helper_memblock_add_range(struct memblock_type *type,
						   phys_addr_t base,
						   phys_addr_t size, int nid,
						   enum memblock_flags flags);
int __init_memblock rust_helper_memblock_remove_range(
	struct memblock_type *type, phys_addr_t base, phys_addr_t size);
int __init_memblock rust_helper_memblock_set_reserved_flag(
	struct memblock_type *type, phys_addr_t base, phys_addr_t size,
	enum memblock_flags flag);
void __init_memblock rust_helper_memblock_reserve_log(phys_addr_t base,
						      phys_addr_t size, int nid,
						      enum memblock_flags flags,
						      unsigned long caller);
void __init_memblock rust_helper_memblock_free_log(phys_addr_t base,
						   phys_addr_t size,
						   unsigned long caller);
phys_addr_t rust_helper_memblock_virt_to_phys(const void *ptr);
bool rust_helper_memblock_slab_available(void);
bool rust_helper_memblock_keep(void);
void rust_helper_memblock_kmemleak_free_part_phys(phys_addr_t base,
						  phys_addr_t size);
void rust_helper_memblock_free_reserved_area(phys_addr_t base,
					     phys_addr_t size);
struct memblock_type *__init_memblock rust_helper_memblock_reserved_type(void);
#endif

#ifdef CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST
int rust_memblock_test_reserve(struct memblock_type *type, phys_addr_t base,
			       phys_addr_t size, int nid,
			       enum memblock_flags flags);
int rust_memblock_test_remove(struct memblock_type *type, phys_addr_t base,
			      phys_addr_t size);
int rust_memblock_test_mark(struct memblock_type *type, phys_addr_t base,
			    phys_addr_t size, enum memblock_flags flag);
bool rust_memblock_test_should_remove(bool slab_available, bool keep);
bool rust_memblock_test_should_release(bool slab_available);

void rust_memblock_test_reset(void);
u32 rust_memblock_test_count(u32 stage);
u32 rust_memblock_test_failure_count(void);
void rust_memblock_test_fail_next(u32 stage);
bool rust_memblock_test_stage(u32 stage);
void rust_memblock_test_observe_concurrent(void);
#endif

#endif /* _LINUX_MEMBLOCK_RESERVATION_STATE_RUST_H */
