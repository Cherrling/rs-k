/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DMA_MAPPING_SYNC_STATE_RUST_H
#define _LINUX_DMA_MAPPING_SYNC_STATE_RUST_H

#include <linux/dma-map-ops.h>
#include <linux/dma-mapping.h>
#include <linux/iommu-dma.h>
#include <linux/kmsan.h>

#ifdef CONFIG_RUST_DMA_MAPPING_SYNC_STATE
void dma_setup_need_sync(struct device *dev);

const struct dma_map_ops *rust_helper_dma_get_ops(struct device *dev);
bool rust_helper_dma_use_iommu(struct device *dev);
bool rust_helper_dma_ops_bypass(struct device *dev);
u64 rust_helper_dma_streaming_mask(struct device *dev);
u64 rust_helper_dma_coherent_mask(struct device *dev);
u64 rust_helper_dma_mask_with_limit(struct device *dev, u64 mask);
u64 rust_helper_dma_direct_required_mask(struct device *dev);
bool rust_helper_dma_dev_is_coherent(struct device *dev);
bool rust_helper_dma_dev_skip_sync(struct device *dev);
void rust_helper_dma_assign_skip_sync(struct device *dev, bool skip);
void rust_helper_dma_set_skip_sync(struct device *dev);
void rust_helper_dma_clear_skip_sync(struct device *dev);
void rust_helper_dma_validate_direction(enum dma_data_direction dir);

bool rust_helper_dma_ops_has_map_phys(const struct dma_map_ops *ops);
dma_addr_t rust_helper_dma_ops_map_phys(const struct dma_map_ops *ops,
					struct device *dev, phys_addr_t phys,
					size_t size,
					enum dma_data_direction dir,
					unsigned long attrs);
bool rust_helper_dma_ops_has_unmap_phys(const struct dma_map_ops *ops);
void rust_helper_dma_ops_unmap_phys(const struct dma_map_ops *ops,
				    struct device *dev, dma_addr_t addr,
				    size_t size, enum dma_data_direction dir,
				    unsigned long attrs);
bool rust_helper_dma_ops_has_map_sg(const struct dma_map_ops *ops);
int rust_helper_dma_ops_map_sg(const struct dma_map_ops *ops,
			       struct device *dev, struct scatterlist *sg,
			       int nents, enum dma_data_direction dir,
			       unsigned long attrs);
bool rust_helper_dma_ops_has_unmap_sg(const struct dma_map_ops *ops);
void rust_helper_dma_ops_unmap_sg(const struct dma_map_ops *ops,
				  struct device *dev, struct scatterlist *sg,
				  int nents, enum dma_data_direction dir,
				  unsigned long attrs);
bool rust_helper_dma_ops_has_sync_single_for_cpu(const struct dma_map_ops *ops);
void rust_helper_dma_ops_sync_single_for_cpu(const struct dma_map_ops *ops,
					     struct device *dev,
					     dma_addr_t addr, size_t size,
					     enum dma_data_direction dir);
bool rust_helper_dma_ops_has_sync_single_for_device(
	const struct dma_map_ops *ops);
void rust_helper_dma_ops_sync_single_for_device(const struct dma_map_ops *ops,
						struct device *dev,
						dma_addr_t addr, size_t size,
						enum dma_data_direction dir);
bool rust_helper_dma_ops_has_sync_sg_for_cpu(const struct dma_map_ops *ops);
void rust_helper_dma_ops_sync_sg_for_cpu(const struct dma_map_ops *ops,
					 struct device *dev,
					 struct scatterlist *sg, int nents,
					 enum dma_data_direction dir);
bool rust_helper_dma_ops_has_sync_sg_for_device(const struct dma_map_ops *ops);
void rust_helper_dma_ops_sync_sg_for_device(const struct dma_map_ops *ops,
					    struct device *dev,
					    struct scatterlist *sg, int nents,
					    enum dma_data_direction dir);
bool rust_helper_dma_ops_has_get_sgtable(const struct dma_map_ops *ops);
int rust_helper_dma_ops_get_sgtable(const struct dma_map_ops *ops,
				    struct device *dev, struct sg_table *sgt,
				    void *cpu_addr, dma_addr_t dma_addr,
				    size_t size, unsigned long attrs);
bool rust_helper_dma_ops_has_mmap(const struct dma_map_ops *ops);
int rust_helper_dma_ops_mmap(const struct dma_map_ops *ops, struct device *dev,
			     struct vm_area_struct *vma, void *cpu_addr,
			     dma_addr_t dma_addr, size_t size,
			     unsigned long attrs);

bool rust_helper_dma_arch_map_phys_direct(struct device *dev, phys_addr_t phys);
bool rust_helper_dma_arch_unmap_phys_direct(struct device *dev,
					    dma_addr_t addr);
bool rust_helper_dma_arch_map_sg_direct(struct device *dev,
					struct scatterlist *sg, int nents);
bool rust_helper_dma_arch_unmap_sg_direct(struct device *dev,
					  struct scatterlist *sg, int nents);

dma_addr_t rust_helper_dma_direct_map_phys(struct device *dev, phys_addr_t phys,
					   size_t size,
					   enum dma_data_direction dir,
					   unsigned long attrs);
void rust_helper_dma_direct_unmap_phys(struct device *dev, dma_addr_t addr,
				       size_t size, enum dma_data_direction dir,
				       unsigned long attrs);
int rust_helper_dma_direct_map_sg(struct device *dev, struct scatterlist *sg,
				  int nents, enum dma_data_direction dir,
				  unsigned long attrs);
void rust_helper_dma_direct_unmap_sg(struct device *dev, struct scatterlist *sg,
				     int nents, enum dma_data_direction dir,
				     unsigned long attrs);
void rust_helper_dma_direct_sync_single_for_cpu(struct device *dev,
						dma_addr_t addr, size_t size,
						enum dma_data_direction dir);
void rust_helper_dma_direct_sync_single_for_device(struct device *dev,
						   dma_addr_t addr, size_t size,
						   enum dma_data_direction dir);
void rust_helper_dma_direct_sync_sg_for_cpu(struct device *dev,
					    struct scatterlist *sg, int nents,
					    enum dma_data_direction dir);
void rust_helper_dma_direct_sync_sg_for_device(struct device *dev,
					       struct scatterlist *sg,
					       int nents,
					       enum dma_data_direction dir);
bool rust_helper_dma_direct_need_sync(struct device *dev, dma_addr_t addr);
int rust_helper_dma_direct_get_sgtable(struct device *dev, struct sg_table *sgt,
				       void *cpu_addr, dma_addr_t dma_addr,
				       size_t size, unsigned long attrs);
bool rust_helper_dma_direct_can_mmap(struct device *dev);
int rust_helper_dma_direct_mmap(struct device *dev, struct vm_area_struct *vma,
				void *cpu_addr, dma_addr_t dma_addr,
				size_t size, unsigned long attrs);

dma_addr_t rust_helper_dma_iommu_map_phys(struct device *dev, phys_addr_t phys,
					  size_t size,
					  enum dma_data_direction dir,
					  unsigned long attrs);
void rust_helper_dma_iommu_unmap_phys(struct device *dev, dma_addr_t addr,
				      size_t size, enum dma_data_direction dir,
				      unsigned long attrs);
int rust_helper_dma_iommu_map_sg(struct device *dev, struct scatterlist *sg,
				 int nents, enum dma_data_direction dir,
				 unsigned long attrs);
void rust_helper_dma_iommu_unmap_sg(struct device *dev, struct scatterlist *sg,
				    int nents, enum dma_data_direction dir,
				    unsigned long attrs);
void rust_helper_dma_iommu_sync_single_for_cpu(struct device *dev,
					       dma_addr_t addr, size_t size,
					       enum dma_data_direction dir);
void rust_helper_dma_iommu_sync_single_for_device(struct device *dev,
						  dma_addr_t addr, size_t size,
						  enum dma_data_direction dir);
void rust_helper_dma_iommu_sync_sg_for_cpu(struct device *dev,
					   struct scatterlist *sg, int nents,
					   enum dma_data_direction dir);
void rust_helper_dma_iommu_sync_sg_for_device(struct device *dev,
					      struct scatterlist *sg, int nents,
					      enum dma_data_direction dir);
int rust_helper_dma_iommu_get_sgtable(struct device *dev, struct sg_table *sgt,
				      void *cpu_addr, dma_addr_t dma_addr,
				      size_t size, unsigned long attrs);
int rust_helper_dma_iommu_mmap(struct device *dev, struct vm_area_struct *vma,
			       void *cpu_addr, dma_addr_t dma_addr, size_t size,
			       unsigned long attrs);

phys_addr_t rust_helper_dma_page_phys(struct page *page, size_t offset);
bool rust_helper_dma_warn_zone_device_page(struct page *page);
bool rust_helper_dma_warn_missing_mask(struct device *dev);
bool rust_helper_dma_warn_bad_sg_error(int error);
void rust_helper_dma_kmsan_map_phys(phys_addr_t phys, size_t size,
				    enum dma_data_direction dir);
void rust_helper_dma_kmsan_map_sg(struct scatterlist *sg, int nents,
				  enum dma_data_direction dir);

void rust_helper_dma_trace_map_phys(struct device *dev, phys_addr_t phys,
				    dma_addr_t addr, size_t size,
				    enum dma_data_direction dir,
				    unsigned long attrs);
void rust_helper_dma_trace_unmap_phys(struct device *dev, dma_addr_t addr,
				      size_t size, enum dma_data_direction dir,
				      unsigned long attrs);
void rust_helper_dma_trace_map_sg(struct device *dev, struct scatterlist *sg,
				  int nents, int ents,
				  enum dma_data_direction dir,
				  unsigned long attrs);
void rust_helper_dma_trace_map_sg_error(struct device *dev,
					struct scatterlist *sg, int nents,
					int error, enum dma_data_direction dir,
					unsigned long attrs);
void rust_helper_dma_trace_unmap_sg(struct device *dev, struct scatterlist *sg,
				    int nents, enum dma_data_direction dir,
				    unsigned long attrs);
void rust_helper_dma_debug_map_phys(struct device *dev, phys_addr_t phys,
				    size_t size, enum dma_data_direction dir,
				    dma_addr_t addr, unsigned long attrs);
void rust_helper_dma_debug_unmap_phys(struct device *dev, dma_addr_t addr,
				      size_t size, enum dma_data_direction dir,
				      unsigned long attrs);
void rust_helper_dma_debug_map_sg(struct device *dev, struct scatterlist *sg,
				  int nents, int ents,
				  enum dma_data_direction dir,
				  unsigned long attrs);
void rust_helper_dma_debug_unmap_sg(struct device *dev, struct scatterlist *sg,
				    int nents, enum dma_data_direction dir,
				    unsigned long attrs);
void rust_helper_dma_trace_sync_single_for_cpu(struct device *dev,
					       dma_addr_t addr, size_t size,
					       enum dma_data_direction dir);
void rust_helper_dma_trace_sync_single_for_device(struct device *dev,
						  dma_addr_t addr, size_t size,
						  enum dma_data_direction dir);
void rust_helper_dma_debug_sync_single_for_cpu(struct device *dev,
					       dma_addr_t addr, size_t size,
					       enum dma_data_direction dir);
void rust_helper_dma_debug_sync_single_for_device(struct device *dev,
						  dma_addr_t addr, size_t size,
						  enum dma_data_direction dir);
void rust_helper_dma_trace_sync_sg_for_cpu(struct device *dev,
					   struct scatterlist *sg, int nents,
					   enum dma_data_direction dir);
void rust_helper_dma_trace_sync_sg_for_device(struct device *dev,
					      struct scatterlist *sg, int nents,
					      enum dma_data_direction dir);
void rust_helper_dma_debug_sync_sg_for_cpu(struct device *dev,
					   struct scatterlist *sg, int nents,
					   enum dma_data_direction dir);
void rust_helper_dma_debug_sync_sg_for_device(struct device *dev,
					      struct scatterlist *sg, int nents,
					      enum dma_data_direction dir);
#endif

#ifdef CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST
void rust_dma_mapping_test_reset(void);
u32 rust_dma_mapping_test_count(u32 stage);
void rust_dma_mapping_test_fail_next(u32 stage);
u32 rust_dma_mapping_test_failure_count(void);
u32 rust_dma_mapping_test_route(bool direct, bool iommu, bool arch_direct,
				bool has_operation);
bool rust_dma_mapping_test_require_coherent_allowed(bool coherent,
						    unsigned long attrs);
void rust_dma_mapping_test_set_ops(const struct dma_map_ops *ops);
void rust_dma_mapping_test_observe_concurrent(void);
#endif

#endif /* _LINUX_DMA_MAPPING_SYNC_STATE_RUST_H */
