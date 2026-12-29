/* NOT TESTED ON HARDWARE / DO NOT DEPLOY. C ABI observations only. */
typedef __UINT32_TYPE__ word;
typedef struct { word x, y, z; } triple;
typedef struct __attribute__((aligned(64))) {
    word magic, generation, count, increment, reserved[12], input[16], output[16];
} frame;
_Static_assert(sizeof(frame)==192 && _Alignof(frame)==64, "layout");
_Static_assert(__builtin_offsetof(frame,input)==64 && __builtin_offsetof(frame,output)==128, "line");
extern word rust_six(word, word, word, word, word, word);
extern float rust_mixed(float, word, float);
extern triple rust_struct(triple, word);

volatile const word c_bias = 9;
word c_six(word a, word b, word c, word d, word e, word f) {
    return a ^ b ^ c ^ d ^ e ^ f;
}
float c_mixed(float a, word b, float c) {
    return a + (float)b*c;
}
triple c_struct(triple a, word b) {
    a.x ^= b;
    return a;
}
word c_calls_rust(word n) {
    word a = rust_six(n, 2, 3, 4, 5, 6);
    union { float f; word bits; } b = {.f = rust_mixed(2, 3, 4)};
    triple z = rust_struct((triple){n,2,3},7);
    return a ^ b.bits ^ z.x ^ c_bias;
}

/* Host-only invocation also checks alignment and fixed-width layout. */
#ifdef NATIVE_LAYOUT_TEST
extern word worker_step(frame *, word);
word c_frame_test(void) {
    frame packet = { .magic = 0x46434d45, .generation = 42, .count = 1, .increment = 1,
                     .input = {0xffffffff}, .output = {7, 8} };
    if (worker_step(&packet, 41) || packet.output[0] != 7) return 0;
    return worker_step(&packet, 42) == 1 && packet.output[0] == 0 && packet.output[1] == 8;
}
#endif
