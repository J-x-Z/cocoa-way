set -euo pipefail
printf 'ARCH_VULKAN_REGRESSION_BEGIN\n'
uname -r
pacman -Q vulkan-tools vulkan-swrast vulkan-virtio mesa
export XDG_RUNTIME_DIR=/run/g0-vulkan-regression
install -d -m 700 "$XDG_RUNTIME_DIR"
export LP_NUM_THREADS=2
timeout 30 vulkaninfo --summary
cc -O2 -Wall -Wextra -Werror /host/Arch/vulkan-workload.c -lvulkan -o /root/g0/vulkan-regression
glslangValidator -V --target-env vulkan1.1 -o /root/g0/compute-regression.spv /host/Arch/compute.comp
timeout 30 /root/g0/vulkan-regression /root/g0/compute-regression.spv /root/g0/compute-readback-regression.bin
printf '%s\n' '4706d6ff50fdf06adc5acdeacb0de0d6a7517bfea428127aa0d2898d9b9f41ce  /root/g0/compute-readback-regression.bin' | sha256sum --check -
printf 'ARCH_VULKAN_REGRESSION_PASS real_dispatch=true hardware_acceleration_not_implied=true\n'
