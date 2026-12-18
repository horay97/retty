#import <Metal/Metal.h>
#import <QuartzCore/CAMetalLayer.h>
#import <objc/runtime.h>
#import <stdatomic.h>

static _Atomic uint64_t frame;
static _Atomic uint64_t displayed[2048];
static _Atomic uint64_t gpu[2048];
static id<CAMetalDrawable> (*acquire)(id, SEL);
static void (*commit)(id, SEL);

static id<CAMetalDrawable> next(id layer, SEL selector) {
    id<CAMetalDrawable> drawable = acquire(layer, selector);
    uint64_t n = frame;
    if (n && NSThread.isMainThread) {
        [drawable addPresentedHandler:^(id<MTLDrawable> d) {
            displayed[n % 2048] = (uint64_t)(d.presentedTime * 1e9);
        }];
    }
    return drawable;
}

static void submit(id<MTLCommandBuffer> buffer, SEL selector) {
    uint64_t n = frame;
    if (n && NSThread.isMainThread) {
        [buffer addCompletedHandler:^(id<MTLCommandBuffer> b) {
            if (b.GPUEndTime > b.GPUStartTime)
                atomic_fetch_add(&gpu[n % 2048], (uint64_t)((b.GPUEndTime - b.GPUStartTime) * 1e9));
        }];
    }
    commit(buffer, selector);
}

void measure_metal(void) {
    @autoreleasepool {
        id<MTLCommandQueue> queue = [MTLCreateSystemDefaultDevice() newCommandQueue];
        Method draw = class_getInstanceMethod(CAMetalLayer.class, @selector(nextDrawable));
        Method send = class_getInstanceMethod([queue.commandBuffer class], @selector(commit));
        if (!draw || !send) abort();
        acquire = (void *)method_setImplementation(draw, (IMP)next);
        commit = (void *)method_setImplementation(send, (IMP)submit);
    }
}

void mark_frame(uint64_t n) {
    displayed[n % 2048] = 0;
    gpu[n % 2048] = 0;
    frame = n;
}

uint64_t presented(uint64_t n) { return displayed[n % 2048]; }
uint64_t gpu_time(uint64_t n) { return gpu[n % 2048]; }
