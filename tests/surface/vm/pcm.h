/* Debian arm64 ALSA runtime ABI, no host audio recording. Use the hardware
   PCM directly: a dummy or resampling plugin would not verify VirtIO. */
typedef struct _snd_pcm snd_pcm_t;
enum { STREAM_PLAYBACK = 0, S16_LE = 2, RW_INTERLEAVED = 3 };
extern int snd_pcm_open(snd_pcm_t **, const char *, int, int);
extern int snd_pcm_set_params(snd_pcm_t *, int, int, unsigned, unsigned, int, unsigned);
extern long snd_pcm_writei(snd_pcm_t *, const void *, unsigned long);
extern int snd_pcm_drain(snd_pcm_t *);
extern int snd_pcm_close(snd_pcm_t *);
extern int dprintf(int, const char *, ...);

static void pcm_ok(const char *stage, long code)
{
    if (code >= 0) return;
    dprintf(2, "PCM %s error: %ld\n", stage, code);
    exit(11);
}

static void play_silence(unsigned window)
{
    snd_pcm_t *pcm;
    static const short stereo[4800][2] = {0};
    pcm_ok("open", snd_pcm_open(&pcm, "cwqa", STREAM_PLAYBACK, 0));
    pcm_ok("configure", snd_pcm_set_params(pcm, S16_LE, RW_INTERLEAVED, 2, 48000, 0, 50000));
    unsigned long sent = 0;
    while (sent < 4800) {
        long n = snd_pcm_writei(pcm, stereo + sent, 4800 - sent);
        pcm_ok("write", n);
        if (!n || (unsigned long)n > 4800 - sent) exit(12);
        sent += n;
    }
    pcm_ok("drain", snd_pcm_drain(pcm));
    pcm_ok("close", snd_pcm_close(pcm));
    dprintf(2, "CW_AUDIO_DRAIN %c 48000 2 %lu\n", window, sent);
}
