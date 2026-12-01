#include <assert.h>
#include "../3rdparty/libuvc/src/stream.c"

static int submissions, frees, fail_after;
#ifdef __ANDROID__
static uvc_stream_handle_t *probe_stream;
static int cancel_count, publish_first_frame;

struct libusb_transfer *libusb_alloc_transfer(int packets) {
  return calloc(1, sizeof(struct libusb_transfer) +
                    packets * sizeof(struct libusb_iso_packet_descriptor));
}

int libusb_cancel_transfer(struct libusb_transfer *transfer) {
  for (int i = 0; i < LIBUVC_NUM_TRANSFER_BUFS; ++i) {
    if (probe_stream->transfers[i] == transfer) {
      ++cancel_count;
      _uvc_free_transfer(probe_stream, i);
      return 0;
    }
  }
  return LIBUSB_ERROR_NOT_FOUND;
}
#endif

int libusb_submit_transfer(struct libusb_transfer *transfer) {
  (void)transfer;
#ifdef __ANDROID__
  if (publish_first_frame && submissions == 1) probe_stream->hold_seq = 1;
#endif
  return submissions++ == fail_after ? LIBUSB_ERROR_NO_MEM : 0;
}
void libusb_free_transfer(struct libusb_transfer *transfer) {
  frees++;
  free(transfer);
}
static void allocate(uvc_stream_handle_t *stream) {
  for (int i = 0; i < LIBUVC_NUM_TRANSFER_BUFS; i++) {
    stream->transfers[i] = calloc(1, sizeof(struct libusb_transfer));
    stream->transfers[i]->buffer = malloc(32);
  }
  submissions = frees = 0;
}

static void test_damaged_payload_drops_the_whole_frame(void) {
  uvc_device_handle_t device = {0};
  uint8_t first[8] = {0}, second[8] = {0};
  uint8_t meta_first[8] = {0}, meta_second[8] = {0};
  uvc_stream_handle_t stream = {
    .devh = &device, .outbuf = first, .holdbuf = second,
    .meta_outbuf = meta_first, .meta_holdbuf = meta_second,
    .seq = 1,
  };
  stream.cur_ctrl.dwMaxVideoFrameSize = sizeof(first);
  pthread_mutex_init(&stream.cb_mutex, NULL);
  pthread_cond_init(&stream.cb_cond, NULL);

  uint8_t start[] = {2, 0, 0xff, 0xd8};
  uint8_t error[] = {2, 0x40, 0x00};
  uint8_t end[] = {2, 2, 0xff, 0xd9};
  uint8_t next[] = {2, 3, 0xff, 0xd8, 0xff, 0xd9};
  _uvc_process_payload(&stream, start, sizeof(start));
  _uvc_process_payload(&stream, error, sizeof(error));
  _uvc_process_payload(&stream, end, sizeof(end));
  assert(stream.hold_seq == 0);

  _uvc_process_payload(&stream, start, sizeof(start));
  _uvc_process_payload(&stream, error, sizeof(error));
  _uvc_process_payload(&stream, next, sizeof(next));
  assert(stream.hold_seq == 3 && stream.hold_bytes == 4);
  assert(memcmp(stream.holdbuf, next + 2, 4) == 0);

  pthread_cond_destroy(&stream.cb_cond);
  pthread_mutex_destroy(&stream.cb_mutex);
}

#ifdef __ANDROID__
static void test_batched_transfer_fallback(void) {
  uvc_device_handle_t device = {0};
  uvc_stream_handle_t stream = {.devh = &device};
  probe_stream = &stream;
  pthread_mutex_init(&stream.cb_mutex, NULL);
  pthread_cond_init(&stream.cb_cond, NULL);
  _uvc_reset_stream(&stream);
  const int packets = UVC_ANDROID_ISO_BATCH_PACKETS;
  int count = (LIBUVC_NUM_TRANSFER_BUFS * 5 + packets - 1) / packets;
  submissions = frees = 0;
  fail_after = 0;
  assert(_uvc_start_batched_iso(&stream, 0x81, 3072, 5, 1843200) == UVC_ERROR_NO_MEM);
  assert(frees == count && submissions == 1);

  submissions = frees = 0;
  fail_after = -1;
  assert(_uvc_start_batched_iso(&stream, 0x81, 3072, 5, 1843200) == UVC_ERROR_TIMEOUT);
  assert(cancel_count == count && frees == count && submissions == count);
  assert(stream.running && !stream.hold_seq && !stream.transfers[0]);

  submissions = frees = 0;
  publish_first_frame = 1;
  assert(_uvc_start_batched_iso(&stream, 0x81, 3072, 5, 1843200) == UVC_SUCCESS);
  assert(submissions == count && stream.transfers[0]->num_iso_packets == packets);
  for (int i = 0; i < count; ++i) _uvc_free_transfer(&stream, i);
  assert(frees == count && !stream.transfers[count]);
  publish_first_frame = 0;
  pthread_cond_destroy(&stream.cb_cond);
  pthread_mutex_destroy(&stream.cb_mutex);
}
#endif

int main(void) {
  test_damaged_payload_drops_the_whole_frame();
  size_t packets = _uvc_iso_packets_per_transfer(1843200, 3072);
#ifdef __ANDROID__
  test_batched_transfer_fallback();
  assert(packets == 5 && packets * 3072 <= 16384);
  assert(_uvc_iso_packets_per_transfer(1843200, 1024) == 16);
#else
  assert(packets == 32);
#endif
  assert(_uvc_iso_packets_per_transfer(100, 3072) == 1);
  uvc_stream_handle_t stream = {0};
  allocate(&stream); fail_after = 0;
  assert(_uvc_submit_transfers(&stream, LIBUVC_NUM_TRANSFER_BUFS) == UVC_ERROR_NO_MEM);
  assert(submissions == 1 && frees == LIBUVC_NUM_TRANSFER_BUFS);
  for (int i = 0; i < LIBUVC_NUM_TRANSFER_BUFS; i++) assert(!stream.transfers[i]);
  allocate(&stream); fail_after = 2;
  assert(_uvc_submit_transfers(&stream, LIBUVC_NUM_TRANSFER_BUFS) == UVC_SUCCESS);
  assert(frees == LIBUVC_NUM_TRANSFER_BUFS - 2);
  for (int i = 0; i < 2; i++) {
    free(stream.transfers[i]->buffer);
    libusb_free_transfer(stream.transfers[i]);
    stream.transfers[i] = NULL;
  }
  return 0;
}
