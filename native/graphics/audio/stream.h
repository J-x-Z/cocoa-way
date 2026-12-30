#ifndef CW_AUDIO_STREAM_H
#define CW_AUDIO_STREAM_H

/* The VM owns the channel. Stop and join before destroying its attachment. */
void *cw_pcm_start(int fd);
void cw_pcm_finish(void *reader);

#endif
