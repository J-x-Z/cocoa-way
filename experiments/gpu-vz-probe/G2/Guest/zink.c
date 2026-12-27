// Offscreen OpenGL ES -> Mesa Zink -> Venus. No window or physical scanout.
#define _GNU_SOURCE
#include <EGL/egl.h>
#include <GLES2/gl2.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

enum { W = 320, H = 180, FRAMES = 120 };

static void check(int condition, const char *stage) {
    if (condition) return;
    fprintf(stderr, "G2_ZINK_ERROR stage=%s egl=%#x gl=%#x\n", stage, eglGetError(), glGetError());
    exit(1);
}

static uint64_t ns(void) {
    struct timespec t;
    check(!clock_gettime(CLOCK_MONOTONIC, &t), "clock");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

// mincore inspects the page cache without faulting in the mapped file.
// The pinned Arch image has 4 KiB pages and libLLVM.so points to libLLVM.so.23.1.
static void llvm_pages(const char *phase) {
    const int fd = open("/usr/lib/libLLVM.so", O_RDONLY | O_CLOEXEC);
    struct stat st;
    check(fd >= 0 && fstat(fd, &st) == 0 && S_ISREG(st.st_mode) &&
          st.st_size > 0 && st.st_size <= 256 * 1024 * 1024 && sysconf(_SC_PAGESIZE) == 4096, "LLVM file");
    const size_t bytes = (size_t)st.st_size, pages = (bytes + 4095) / 4096;
    unsigned char vec[65536];
    void *p = mmap(NULL, bytes, PROT_NONE, MAP_SHARED, fd, 0);
    check(p != MAP_FAILED && mincore(p, bytes, vec) == 0, "mincore");
    size_t cached = 0;
    for (size_t i = 0; i < pages; ++i) cached += vec[i] & 1;
    check(munmap(p, bytes) == 0 && close(fd) == 0, "LLVM close");
    printf("G2_ZINK_PAGES %s %zu %zu\n", phase, cached, pages);
}

struct mark {
    uint64_t ns;
    struct rusage r;
};

static struct mark sample(void) {
    struct mark now = { .ns = ns() };
    check(!getrusage(RUSAGE_SELF, &now.r), "rusage");
    return now;
}

static int64_t us(struct timeval t) {
    return (int64_t)t.tv_sec * 1000000 + t.tv_usec;
}

static void stage(struct mark *p, const char *name) {
    const struct mark end = sample();
    printf("G2_ZINK_STAGE %s %llu %lld %ld %ld %ld %ld %ld\n", name,
           (unsigned long long)(end.ns - p->ns),
           (long long)(us(end.r.ru_utime) + us(end.r.ru_stime) - us(p->r.ru_utime) - us(p->r.ru_stime)),
           end.r.ru_inblock - p->r.ru_inblock, end.r.ru_majflt - p->r.ru_majflt,
           end.r.ru_minflt - p->r.ru_minflt, end.r.ru_nvcsw - p->r.ru_nvcsw,
           end.r.ru_nivcsw - p->r.ru_nivcsw);
    *p = end;
}

static GLuint shader(GLenum kind, const char *source) {
    GLuint handle = glCreateShader(kind);
    glShaderSource(handle, 1, &source, NULL);
    glCompileShader(handle);
    GLint ok;
    glGetShaderiv(handle, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        char log[1024] = {0};
        glGetShaderInfoLog(handle, sizeof(log), NULL, log);
        fprintf(stderr, "%s\n", log);
        check(0, "shader");
    }
    return handle;
}

static GLuint program(const char *source) {
    GLuint vs = shader(GL_VERTEX_SHADER,
        "attribute vec2 position; void main(){ gl_Position=vec4(position,0.,1.); }");
    GLuint fs = shader(GL_FRAGMENT_SHADER, source);
    GLuint id = glCreateProgram();
    glAttachShader(id, vs);
    glAttachShader(id, fs);
    glBindAttribLocation(id, 0, "position");
    glLinkProgram(id);
    glDeleteShader(vs);
    glDeleteShader(fs);
    GLint ok;
    glGetProgramiv(id, GL_LINK_STATUS, &ok);
    check(ok, "link");
    return id;
}

static void verify(const uint8_t *pixels, unsigned frame) {
    for (unsigned y = 0; y < H; ++y) {
        for (unsigned x = 0; x < W; ++x) {
            unsigned u = W - 1 - x;
            const uint8_t expected[] = {u + 2*y + frame*5, y + frame*3, u + frame, 255};
            const uint8_t *p = pixels + 4 * (y * W + x);
            if (memcmp(p, expected, 4)) {
                fprintf(stderr, "G2_ZINK_PIXEL_MISMATCH f=%u x=%u y=%u actual=%02x%02x%02x%02x\n",
                        frame, x, y, p[0], p[1], p[2], p[3]);
                exit(2);
            }
        }
    }
}

int main(void) {
    llvm_pages("before");
    struct mark previous = sample();
    uint64_t start = previous.ns;
    EGLDisplay d = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    stage(&previous, "display");
    EGLint major, minor;
    check(d != EGL_NO_DISPLAY && eglInitialize(d, &major, &minor), "display");
    stage(&previous, "initialize");
    printf("G2_ZINK_EGL %d.%d vendor=%s\n", major, minor, eglQueryString(d, EGL_VENDOR));
    check(eglBindAPI(EGL_OPENGL_ES_API), "api");
    const EGLint req[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_NONE};
    EGLConfig config;
    EGLint n;
    check(eglChooseConfig(d, req, &config, 1, &n) && n == 1, "config");
    const EGLint attrs[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    EGLContext ctx = eglCreateContext(d, config, EGL_NO_CONTEXT, attrs);
    check(ctx != EGL_NO_CONTEXT, "context");
    stage(&previous, "context");
    check(eglMakeCurrent(d, EGL_NO_SURFACE, EGL_NO_SURFACE, ctx), "current");
    stage(&previous, "current");
    const char *renderer = (const char *)glGetString(GL_RENDERER);
    check(renderer != NULL, "renderer");
    printf("G2_ZINK_RENDERER %s\nG2_ZINK_GL %s\n", renderer, glGetString(GL_VERSION));
    check(strstr(renderer, "zink") && strstr(renderer, "Apple") &&
          !strstr(renderer, "llvmpipe") && !strstr(renderer, "lavapipe"), "hardware");
    // Do not require ES3 or rely on integer textures, border colors or NPOT repeats.
    GLuint fill = program("precision highp float; uniform float frame;"
        "void main(){ vec2 p=floor(gl_FragCoord.xy);"
        "vec3 c=vec3(p.x+frame,p.y+3.*frame,p.x+2.*p.y+5.*frame);"
        "gl_FragColor=vec4(mod(c,256.)/255.,1.); }");
    GLuint flip = program("precision highp float; uniform highp sampler2D src; uniform vec2 extent;"
        "void main(){ vec2 p=gl_FragCoord.xy/extent;"
        "gl_FragColor=texture2D(src,vec2(1.-p.x,p.y)).bgra; }");
    GLint uniform = glGetUniformLocation(fill, "frame");
    GLint extent = glGetUniformLocation(flip, "extent");
    check(uniform >= 0 && extent >= 0, "uniform");
    glUseProgram(flip);
    stage(&previous, "programs");
    glUniform2f(extent, W, H);
    GLuint vbo, tex[2], fb[2];
    const GLfloat points[] = {-1,-1, 3,-1, -1,3};
    glGenBuffers(1, &vbo);
    glBindBuffer(GL_ARRAY_BUFFER, vbo);
    glBufferData(GL_ARRAY_BUFFER, sizeof(points), points, GL_STATIC_DRAW);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 0, NULL);
    glEnableVertexAttribArray(0);
    glGenTextures(2, tex);
    glGenFramebuffers(2, fb);
    for (int i = 0; i < 2; ++i) {
        glBindTexture(GL_TEXTURE_2D, tex[i]);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, W, H, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
        glBindFramebuffer(GL_FRAMEBUFFER, fb[i]);
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex[i], 0);
        check(glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE, "framebuffer");
    }
    glDisable(GL_DITHER);
    glViewport(0, 0, W, H);
    check(glGetError() == GL_NO_ERROR, "setup");
    stage(&previous, "buffers");
    printf("G2_ZINK_SETUP ns=%llu\n", (unsigned long long)(previous.ns-start));
    llvm_pages("after");
    static uint8_t pixels[W * H * 4];
    for (unsigned frame = 0; frame < FRAMES; ++frame) {
        uint64_t t0 = ns();
        glBindTexture(GL_TEXTURE_2D, 0);
        glBindFramebuffer(GL_FRAMEBUFFER, fb[0]);
        glUseProgram(fill);
        glUniform1f(uniform, frame);
        glDrawArrays(GL_TRIANGLES, 0, 3);
        glBindFramebuffer(GL_FRAMEBUFFER, fb[1]);
        glBindTexture(GL_TEXTURE_2D, tex[0]);
        glUseProgram(flip);
        glDrawArrays(GL_TRIANGLES, 0, 3);
        uint64_t t1 = ns();
        glReadPixels(0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
        uint64_t t2 = ns();
        check(glGetError() == GL_NO_ERROR, "render");
        verify(pixels, frame);
        printf("G2_ZINK_FRAME %u %llu %llu\n", frame, (unsigned long long)(t1-t0), (unsigned long long)(t2-t1));
    }
    glUseProgram(0);
    glDisableVertexAttribArray(0);
    glDeleteBuffers(1, &vbo);
    glDeleteFramebuffers(2, fb);
    glDeleteTextures(2, tex);
    glDeleteProgram(fill);
    glDeleteProgram(flip);
    glFinish();
    check(glGetError() == GL_NO_ERROR, "cleanup");
    check(eglMakeCurrent(d, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT) &&
          eglDestroyContext(d, ctx) && eglTerminate(d), "terminate");
    printf("G2_ZINK_PASS frames=%d width=%d height=%d checked=%d\n", FRAMES, W, H, W*H*FRAMES);
    return 0;
}
