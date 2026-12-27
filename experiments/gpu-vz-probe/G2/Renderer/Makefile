G2 := $(abspath ..)
SOURCE ?= $(G2)/.build/deps/virglrenderer-50282235
RENDERER_BUILD ?= $(G2)/.build/renderer-native-20261105/out-thread
OUT ?= $(G2)/.build/renderer-shim
CC := /usr/bin/clang
HOMEBREW_PREFIX ?= $(shell brew --prefix)
TEST ?= transport-test
CPPFLAGS := -I$(CURDIR) -I$(SOURCE)/src -I$(RENDERER_BUILD)/src \
  -isystem $(RENDERER_BUILD)/subprojects/venus-protocol-1.1.3 \
  -I"$(HOMEBREW_PREFIX)/opt/vulkan-headers/include"
CFLAGS := -std=c17 -arch arm64 -O1 -g -Wall -Wextra -Werror -pedantic -D_DARWIN_C_SOURCE
ifeq ($(TIMELINE),1)
CPPFLAGS += -DG2_TIMELINE -I$(G2)/Timeline
$(OUT)/Shim.o: $(G2)/Timeline/Timeline.h
endif

.DEFAULT_GOAL := all

.PHONY: all
all: $(OUT)/$(TEST)

$(OUT):
	mkdir -p $@

$(OUT)/%.o: %.c Shim.h NativeMemory.h vn_cs.h vn_ring.h | $(OUT)
	$(CC) $(CPPFLAGS) $(CFLAGS) -c $< -o $@

$(OUT)/transport-test: $(OUT)/Shim.o $(OUT)/TransportTest.o
	$(CC) -arch arm64 $^ $(RENDERER_BUILD)/src/libvirglrenderer.1.dylib \
	  -Wl,-rpath,$(RENDERER_BUILD)/src -o $@

$(OUT)/memory-test: $(OUT)/Shim.o $(OUT)/NativeMemory.o $(OUT)/MemoryTest.o
	$(CC) -arch arm64 $^ $(RENDERER_BUILD)/src/libvirglrenderer.1.dylib \
	  -Wl,-rpath,$(RENDERER_BUILD)/src -o $@

$(OUT)/reset-test: $(OUT)/Shim.o $(OUT)/NativeMemory.o $(OUT)/ResetNativeTest.o
	$(CC) -arch arm64 $^ $(RENDERER_BUILD)/src/libvirglrenderer.1.dylib \
	  -Wl,-rpath,$(RENDERER_BUILD)/src -o $@

$(OUT)/libg2-native.a: $(OUT)/Shim.o $(OUT)/NativeMemory.o
	/usr/bin/ar rcs $@ $^

$(OUT)/VeeShim.o: Shim.c Shim.h vn_cs.h vn_ring.h | $(OUT)
	$(CC) $(CPPFLAGS) $(CFLAGS) -Dg2_renderer_open=g2_vee_renderer_open -c $< -o $@

$(OUT)/VeeMoltenVK.o: CPPFLAGS += -DG2_VEE_MVK_DIR='"$(G2)/.build/play/vee-mvk/lib"' \
  -DG2_VEE_MVK_SHA256='"$(VEE_MVK_SHA256)"'

$(OUT)/libg2-native-vee.a: $(OUT)/VeeMoltenVK.o $(OUT)/VeeShim.o $(OUT)/NativeMemory.o
	/usr/bin/ar rcs $@ $^
