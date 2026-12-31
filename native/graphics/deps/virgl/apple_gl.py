"""Desktop GL-only fallback for the pinned renderer when libepoxy is unavailable.

Apple exports core GL through 4.1. For optional entry points use Khronos types
and the real framework symbol, never a successful no-op. Not an epoxy package.
"""
from pathlib import Path
import re
import xml.etree.ElementTree as ET


def header_file(tree: Path, registry: Path, sdk: Path):
    src = tree / "src"
    names = set()
    for path in [src / "virglrenderer.c", *(src / "vrend").glob("*.[ch]")]:
        names.update(re.findall(r"\b(?:gl[A-Z]|GL_)\w+", path.read_text()))
    gl = ET.parse(registry)
    apple = (sdk / "System/Library/Frameworks/OpenGL.framework/Headers/gl3.h").read_text()
    names.difference_update(re.findall(r"\bgl[A-Z]\w+", apple))
    header = [r"""
#pragma once
#define GL_SILENCE_DEPRECATION
#include <OpenGL/gl3.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <dlfcn.h>
typedef void *GLeglImageOES;
typedef void (*GLDEBUGPROC)(GLenum, GLenum, GLuint, GLenum, GLsizei, const GLchar *, const void *);
static inline bool epoxy_is_desktop_gl(void) {
    const char *s = (const char *)glGetString(GL_VERSION);
    return s && strncmp(s, "OpenGL ES", 9);
}
static inline int epoxy_gl_version(void) {
    int a, b;
    const char *s = (const char *)glGetString(GL_VERSION);
    return s && sscanf(s, "%d.%d", &a, &b) == 2 ? 10 * a + b : 0;
}
static inline bool epoxy_has_gl_extension(const char *name) {
    GLint count = 0;
    glGetIntegerv(GL_NUM_EXTENSIONS, &count);
    for (GLint i = 0; i < count; ++i) {
        const char *s = (const char *)glGetStringi(GL_EXTENSIONS, i);
        if (s && strcmp(name, s) == 0) return true;
    }
    return false;
}
static inline void *cw_gl_entry(const char *name) {
    void *sym = dlsym(RTLD_DEFAULT, name);
    if (!sym) {
        fprintf(stderr, "unsupported Apple GL entry: %s\n", name);
        _Exit(78);
    }
    return sym;
}
"""]
    for enum in gl.iterfind("enums/enum"):
        name = enum.get("name")
        # vrend_formats.c uses token pasting for the ASTC block sizes.
        if (name in names or "_ASTC_" in name) and enum.get("api", "gl") == "gl":
            header.append(f"#ifndef {name}\n#define {name} {enum.attrib['value']}\n#endif")
    for cmd in gl.iterfind("commands/command"):
        name = cmd.findtext("proto/name")
        if name not in names:
            continue
        ret = "".join(cmd.find("proto").itertext()).removesuffix(name)
        params = ", ".join("".join(p.itertext()) for p in cmd.findall("param")) or "void"
        header.append(f'#define {name} (({ret}(*)({params}))cw_gl_entry("{name}"))')
    (src / "epoxy").mkdir(exist_ok=True)
    (src / "epoxy/gl.h").write_text("\n".join(header) + "\n")


def configure(tree: Path, registry: Path, sdk: Path):
    header_file(tree, registry, sdk)
    # The archive is private to this build. Do not expose a synthetic epoxy.pc.
    build = tree / "meson.build"
    dep = "epoxy_dep = dependency('epoxy', version: '>= 1.5.4')"
    text = build.read_text()
    if text.count(dep) != 1:
        raise ValueError("unexpected upstream dependency declaration")
    build.write_text(text.replace(dep, "epoxy_dep = dependency('appleframeworks', modules: ['OpenGL'])"))
