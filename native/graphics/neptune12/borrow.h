#ifndef CWSI_BORROW_H
#define CWSI_BORROW_H
/* Private, static link between scanout.c and the optional pinned vkd3d
 * resource unit. No pointer or handle from this interface crosses the VM. */
bool cwsi_allows_export(VkDevice vk);
bool cwsi_export_extent(VkDevice vk, uint32_t width, uint32_t height);
VkImage cwsi_committed_image(VkDevice vk, ID3D12Resource *src);
#endif
