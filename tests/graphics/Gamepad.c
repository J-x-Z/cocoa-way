// Link against the same gamepad.aeth object as the macOS viewer.
#include <assert.h>
#include <stdint.h>
#include <string.h>

#include "../../native/graphics/core/gamepad.h"

static void reject(const uint8_t *bytes, uint32_t n, uint32_t seq) {
    uint32_t dst[8], old[8];
    memset(old, 0xa5, sizeof old);
    memcpy(dst, old, sizeof dst);
    assert(!cw_pad_decode_v1(bytes, n, seq, dst));
    assert(!memcmp(dst, old, sizeof dst));
}

int main(void) {
    const uint8_t golden[24] = {
        'C','W','P','1', 1,2,3,4, 0xf9,0xf3,0,255,
        1,128,255,255,0,0,255,127, 1,0,0,0
    };
    uint32_t words[] = {1, 0xf3f9, 0, 255, (uint32_t)-32767, UINT32_MAX, 0, 32767};
    uint32_t out[8];
    uint8_t buf[32] = {0};
    for (unsigned align = 0; align < 4; ++align) {
        uint8_t *p = buf+align;
        uint32_t seq = 0x04030201;
        assert(cw_pad_encode_v1(words, seq, p, 24) == 1 && !memcmp(golden, p, 24));
        assert(cw_pad_decode_v1(p, 24, seq, out) == 1 && !memcmp(out, words, sizeof out));
        for (unsigned n=0; n<=25; ++n) if (n != 24) reject(p,n,seq);
        reject(p,24,seq-1);
        reject(p,24,0);
        for (unsigned i=0; i<24; ++i) {
            if (i>=8 && i<20) continue;
            p[i] ^= 1;
            reject(p,24,seq);
            p[i] ^= 1;
        }
        p[12] = 0; // -32768 is not a valid axis.
        reject(p,24,seq);
    }
    memset(words,0,sizeof words);
    assert(cw_pad_encode_v1(words, UINT32_MAX, buf, 24));
    assert(cw_pad_decode_v1(buf, 24, UINT32_MAX, out) && !memcmp(out,words,sizeof out));
    buf[11]=1;
    reject(buf,24,UINT32_MAX);
    assert(!cw_pad_encode_v1(words,0,buf,24));
    words[0]=1;
    for (uint32_t i=0; i<=UINT16_MAX; ++i) {
        words[1]=i;
        int valid=!(i&0x0c00) && (i&3)!=3 && (i&12)!=12;
        assert(cw_pad_encode_v1(words,1,buf,24)==(uint32_t)valid);
        if (valid) {
            assert(cw_pad_decode_v1(buf,24,1,out));
            assert(!memcmp(out, words, sizeof out));
        }
    }
    words[1]=0;
    for (unsigned i=2; i<8; ++i) {
        words[i]=i<4?256:32768;
        assert(!cw_pad_encode_v1(words,1,buf,24));
        words[i]=0;
    }
}
