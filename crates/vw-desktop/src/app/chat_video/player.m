#import <AVFoundation/AVFoundation.h>
#import <CoreVideo/CoreVideo.h>

@interface ShijuChatVideo : NSObject
@property(nonatomic, strong) AVPlayer *player;
@property(nonatomic, strong) AVPlayerItemVideoOutput *output;
@property(nonatomic) CGAffineTransform transform;
@property(nonatomic) BOOL hasVideo;
@property(nonatomic) BOOL ended;
@property(nonatomic, strong) id endObserver;
@end

@implementation ShijuChatVideo
@end

void *shiju_chat_video_open(const char *path) {
    @autoreleasepool {
        NSString *filename = [[NSFileManager defaultManager]
            stringWithFileSystemRepresentation:path length:strlen(path)];
        if (filename == nil) return NULL;

        NSURL *url = [NSURL fileURLWithPath:filename isDirectory:NO];
        NSMutableDictionary *options = [@{
            AVURLAssetReferenceRestrictionsKey: @(AVAssetReferenceRestrictionForbidAll)
        } mutableCopy];
        if (@available(macOS 14.0, *)) {
            options[AVURLAssetOverrideMIMETypeKey] = @"video/mp4";
        }
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url options:options];
        AVPlayerItem *item = [AVPlayerItem playerItemWithAsset:asset];
        ShijuChatVideo *video = [ShijuChatVideo new];
        video.output = [[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{
            (NSString *)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA)
        }];
        [item addOutput:video.output];
        video.player = [AVPlayer playerWithPlayerItem:item];
        __weak ShijuChatVideo *weakVideo = video;
        video.endObserver = [[NSNotificationCenter defaultCenter]
            addObserverForName:AVPlayerItemDidPlayToEndTimeNotification
            object:item queue:[NSOperationQueue mainQueue]
            usingBlock:^(NSNotification *notification) {
                (void)notification;
                weakVideo.ended = YES;
            }];
        [video.player play];
        return (__bridge_retained void *)video;
    }
}

void shiju_chat_video_close(void *handle) {
    @autoreleasepool {
        ShijuChatVideo *video = (__bridge_transfer ShijuChatVideo *)handle;
        [[NSNotificationCenter defaultCenter] removeObserver:video.endObserver];
        [video.player pause];
    }
}

void shiju_chat_video_play(void *handle, bool restart) {
    @autoreleasepool {
        ShijuChatVideo *video = (__bridge ShijuChatVideo *)handle;
        if (restart) {
            video.ended = NO;
            [video.player seekToTime:kCMTimeZero];
        }
        [video.player play];
    }
}

void shiju_chat_video_pause(void *handle) {
    ShijuChatVideo *video = (__bridge ShijuChatVideo *)handle;
    [video.player pause];
}

// Copy into an Iced-sized RGBA buffer, applying the track's display orientation.
static bool copy_frame(ShijuChatVideo *video, CVPixelBufferRef buffer, uint8_t *rgba,
                       uint32_t edge, uint32_t *width, uint32_t *height) {
    size_t sourceWidth = CVPixelBufferGetWidth(buffer);
    size_t sourceHeight = CVPixelBufferGetHeight(buffer);
    if (sourceWidth == 0 || sourceHeight == 0) return false;
    CGRect bounds = CGRectApplyAffineTransform(
        CGRectMake(0, 0, sourceWidth, sourceHeight), video.transform);
    double longest = fmax(bounds.size.width, bounds.size.height);
    if (!isfinite(longest) || longest <= 0) return false;
    double scale = fmin(1, edge / longest);
    *width = (uint32_t)fmax(1, round(bounds.size.width * scale));
    *height = (uint32_t)fmax(1, round(bounds.size.height * scale));
    CGAffineTransform inverse = CGAffineTransformInvert(video.transform);

    if (CVPixelBufferLockBaseAddress(buffer, kCVPixelBufferLock_ReadOnly) != kCVReturnSuccess)
        return false;
    const uint8_t *base = CVPixelBufferGetBaseAddress(buffer);
    size_t stride = CVPixelBufferGetBytesPerRow(buffer);
    if (base != NULL) {
        for (uint32_t y = 0; y < *height; y++) {
            for (uint32_t x = 0; x < *width; x++) {
                CGPoint display = CGPointMake(
                    bounds.origin.x + (x + 0.5) * bounds.size.width / *width,
                    bounds.origin.y + (y + 0.5) * bounds.size.height / *height);
                CGPoint source = CGPointApplyAffineTransform(display, inverse);
                size_t sx = (size_t)fmax(0, fmin(sourceWidth - 1, source.x));
                size_t sy = (size_t)fmax(0, fmin(sourceHeight - 1, source.y));
                const uint8_t *pixel = base + sy * stride + sx * 4;
                *rgba++ = pixel[2];
                *rgba++ = pixel[1];
                *rgba++ = pixel[0];
                *rgba++ = 255;
            }
        }
    }
    CVPixelBufferUnlockBaseAddress(buffer, kCVPixelBufferLock_ReadOnly);
    return base != NULL;
}

// -1: failed, 0: waiting, 1: frame, 2: ended.
int shiju_chat_video_frame(void *handle, uint8_t *rgba, uint32_t edge,
                           uint32_t *width, uint32_t *height) {
    @autoreleasepool {
        ShijuChatVideo *video = (__bridge ShijuChatVideo *)handle;
        AVPlayerItem *item = video.player.currentItem;
        if (video.player.status == AVPlayerStatusFailed || item.status == AVPlayerItemStatusFailed)
            return -1;
        if (item.status != AVPlayerItemStatusReadyToPlay) return 0;
        if (!video.hasVideo) {
            for (AVPlayerItemTrack *track in item.tracks) {
                if (track.enabled && [track.assetTrack.mediaType isEqualToString:AVMediaTypeVideo]) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
                    video.transform = track.assetTrack.preferredTransform;
#pragma clang diagnostic pop
                    video.hasVideo = YES;
                    break;
                }
            }
            if (!video.hasVideo) return -1;
        }

        CMTime time = item.currentTime;
        if ([video.output hasNewPixelBufferForItemTime:time]) {
            CVPixelBufferRef buffer = [video.output copyPixelBufferForItemTime:time
                                                          itemTimeForDisplay:NULL];
            if (buffer != NULL) {
                bool copied = copy_frame(video, buffer, rgba, edge, width, height);
                CVPixelBufferRelease(buffer);
                if (copied) return 1;
            }
        }
        return video.ended ? 2 : 0;
    }
}
