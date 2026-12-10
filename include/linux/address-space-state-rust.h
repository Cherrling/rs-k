/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_ADDRESS_SPACE_STATE_RUST_H
#define _LINUX_ADDRESS_SPACE_STATE_RUST_H

#include <linux/fs.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_ADDRESS_SPACE_STATE

void rust_helper_address_space_clear(struct address_space *mapping);
void rust_helper_address_space_init_xarray(struct address_space *mapping);
void rust_helper_address_space_init_mmap_rwsem(struct address_space *mapping);
void rust_helper_address_space_init_private_lock(struct address_space *mapping);
void rust_helper_address_space_init_i_mmap(struct address_space *mapping);

void rust_helper_address_space_set_exiting(struct address_space *mapping);
bool rust_helper_address_space_is_empty(const struct address_space *mapping);
void rust_helper_address_space_cycle_xarray_lock(struct address_space *mapping);
void rust_helper_address_space_unmap_pages(struct address_space *mapping,
					   unsigned long first,
					   unsigned long last, bool skip_cows);

struct address_space *
rust_helper_address_space_inode_mapping(const struct inode *inode);
loff_t rust_helper_address_space_i_size_read(const struct inode *inode);
void rust_helper_address_space_i_size_write(struct inode *inode, loff_t size);
void rust_helper_address_space_pagecache_isize_extended(struct inode *inode,
							loff_t from, loff_t to);

#endif /* CONFIG_RUST_ADDRESS_SPACE_STATE */

#ifdef CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST

void rust_address_space_test_reset(void);
u32 rust_address_space_test_count(u32 stage);
u32 rust_address_space_test_failure_count(void);
void rust_address_space_test_fail_next(u32 stage);
int rust_address_space_test_simulate_failure(u32 stage);

#define RUST_ADDRESS_SPACE_TEST_INIT_ENTRY 0
#define RUST_ADDRESS_SPACE_TEST_INIT_CLEAR 1
#define RUST_ADDRESS_SPACE_TEST_INIT_XARRAY 2
#define RUST_ADDRESS_SPACE_TEST_INIT_MMAP_RWSEM 3
#define RUST_ADDRESS_SPACE_TEST_INIT_PRIVATE_LOCK 4
#define RUST_ADDRESS_SPACE_TEST_INIT_I_MMAP 5
#define RUST_ADDRESS_SPACE_TEST_UNMAP_PAGES_ENTRY 6
#define RUST_ADDRESS_SPACE_TEST_UNMAP_PAGES_RANGE 7
#define RUST_ADDRESS_SPACE_TEST_UNMAP_PAGES_LOCK 8
#define RUST_ADDRESS_SPACE_TEST_UNMAP_PAGES_PUBLISH 9
#define RUST_ADDRESS_SPACE_TEST_UNMAP_RANGE_ENTRY 10
#define RUST_ADDRESS_SPACE_TEST_UNMAP_RANGE_NORMALIZE 11
#define RUST_ADDRESS_SPACE_TEST_UNMAP_RANGE_CLAMP 12
#define RUST_ADDRESS_SPACE_TEST_UNMAP_RANGE_PUBLISH 13
#define RUST_ADDRESS_SPACE_TEST_TRUNCATE_PAGES_ENTRY 14
#define RUST_ADDRESS_SPACE_TEST_TRUNCATE_PAGES_RANGE 15
#define RUST_ADDRESS_SPACE_TEST_FINAL_ENTRY 16
#define RUST_ADDRESS_SPACE_TEST_FINAL_EXITING 17
#define RUST_ADDRESS_SPACE_TEST_FINAL_BARRIER 18
#define RUST_ADDRESS_SPACE_TEST_FINAL_TRUNCATE 19
#define RUST_ADDRESS_SPACE_TEST_INVALIDATE_ENTRY 20
#define RUST_ADDRESS_SPACE_TEST_INVALIDATE_RANGE 21
#define RUST_ADDRESS_SPACE_TEST_PAGECACHE_ENTRY 22
#define RUST_ADDRESS_SPACE_TEST_PAGECACHE_FIRST_UNMAP 23
#define RUST_ADDRESS_SPACE_TEST_PAGECACHE_TRUNCATE 24
#define RUST_ADDRESS_SPACE_TEST_PAGECACHE_SECOND_UNMAP 25
#define RUST_ADDRESS_SPACE_TEST_SETSIZE_ENTRY 26
#define RUST_ADDRESS_SPACE_TEST_SETSIZE_READ 27
#define RUST_ADDRESS_SPACE_TEST_SETSIZE_WRITE 28
#define RUST_ADDRESS_SPACE_TEST_SETSIZE_EXTEND 29
#define RUST_ADDRESS_SPACE_TEST_SETSIZE_TRUNCATE 30
#define RUST_ADDRESS_SPACE_TEST_RANGE_ENTRY 31
#define RUST_ADDRESS_SPACE_TEST_RANGE_NORMALIZE 32
#define RUST_ADDRESS_SPACE_TEST_RANGE_UNMAP 33
#define RUST_ADDRESS_SPACE_TEST_RANGE_TRUNCATE 34
#define RUST_ADDRESS_SPACE_TEST_STAGE_COUNT 35

#endif /* CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST */

#endif /* _LINUX_ADDRESS_SPACE_STATE_RUST_H */
