ROOT ?= /host
OUT ?= /run/g2-venus
GEN := $(ROOT)/.build/renderer-native-20261105/out-thread/subprojects/venus-protocol-1.1.3
CC := gcc
CPPFLAGS := -I$(ROOT)/Renderer -I/usr/include/libdrm \
  -I$(ROOT)/.build/deps/virglrenderer-50282235/src \
  -isystem $(GEN) -isystem $(ROOT)/.build/deps/vulkan-headers-local/include
CFLAGS := -std=c17 -D_GNU_SOURCE -O1 -Wall -Wextra -Werror
OBJECTS := $(OUT)/NativeMemory.o $(OUT)/venus-drm.o $(OUT)/venus-queue.o
.PHONY: all
all: $(OUT)/venus-queue
$(OUT)/NativeMemory.o: $(ROOT)/Renderer/NativeMemory.c
	$(CC) $(CPPFLAGS) $(CFLAGS) -c $< -o $@
$(OUT)/%.o: $(ROOT)/Guest/%.c
	$(CC) $(CPPFLAGS) $(CFLAGS) -c $< -o $@
$(OUT)/venus-queue: $(OBJECTS)
	$(CC) $^ -o $@
