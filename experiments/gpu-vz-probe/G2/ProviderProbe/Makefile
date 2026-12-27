ROOT := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
SDK := $(shell xcrun --show-sdk-path)
OUT := $(ROOT)/.build
HOMEBREW_PREFIX ?= $(shell brew --prefix)
HEADERS := $(HOMEBREW_PREFIX)/opt/vulkan-headers/include
PROVIDER := $(HOMEBREW_PREFIX)/opt/molten-vk/lib

.PHONY: all
all: $(OUT)/provider-probe

$(OUT)/provider-probe: $(ROOT)/Provider.m
	@python3 -I -B -S "$(ROOT)/../Paths.py" "$(ROOT)" >/dev/null
	@mkdir -p "$(OUT)/tmp" "$(OUT)/home"
	HOME="$(OUT)/home" TMPDIR="$(OUT)/tmp/" xcrun clang -std=c17 -O1 -fobjc-arc -fno-modules \
		-Wall -Wextra -Werror -Wno-missing-field-initializers -isysroot "$(SDK)" -arch arm64 \
		-I"$(HEADERS)" "$<" -L"$(PROVIDER)" -lMoltenVK -Wl,-rpath,"$(PROVIDER)" \
		-framework Foundation -framework Metal -o "$@"
