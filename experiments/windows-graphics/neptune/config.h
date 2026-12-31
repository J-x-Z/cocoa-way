/* Minimal Darwin configuration for virglrenderer's Neptune sources only. */
#pragma once
#if !defined(__APPLE__) || !defined(__aarch64__)
#error This standalone probe targets arm64 macOS.
#endif
#define ENABLE_NEPTUNE 1
#define ENABLE_METAL 1
#define VIRGL_RENDERER_UNSTABLE_APIS 1
#define PIPE_ARCH_AARCH64 1
#define UTIL_ARCH_LITTLE_ENDIAN 1
#define UTIL_ARCH_BIG_ENDIAN 0
#define HAVE_DLFCN_H 1
#define HAVE_PTHREAD 1
#define HAVE_SYS_SELECT_H 1
#define HAVE_SYS_UIO_H 1
#define HAVE_STRTOK_R 1
#define HAVE_TIMESPEC_GET 1
#define HAVE_FUNC_ATTRIBUTE_PACKED 1
#define HAVE_FUNC_ATTRIBUTE_ALIGNED 1
#define HAVE_FUNC_ATTRIBUTE_UNUSED 1
