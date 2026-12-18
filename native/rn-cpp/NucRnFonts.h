#pragma once

#ifdef __OBJC__
#import <CoreText/CoreText.h>
#import <UIKit/UIKit.h>

// Fabric picks weights from the native family. Keep a CSS alias local to this stylesheet,
// including when the app (e.g. expo-font) already owns the PostScript name.
static inline NSString *NucRnRegisterFont(NSString *data)
{
  NSData *bytes = [[NSData alloc] initWithBase64EncodedString:data options:0];
  if (!bytes.length) return @"";
  CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)bytes);
  if (!provider) return @"";
  CGFontRef face = CGFontCreateWithDataProvider(provider);
  CGDataProviderRelease(provider);
  if (!face) return @"";
  NSString *name = CFBridgingRelease(CGFontCopyPostScriptName(face));
  UIFont *loaded = name ? [UIFont fontWithName:name size:12] : nil;
  if (loaded) {
    // A different file with the same PostScript name must not replace an app or system font.
    CGFontRef existing = CTFontCopyGraphicsFont((__bridge CTFontRef)loaded, nullptr);
    NSData *a = CFBridgingRelease(CGFontCopyTableForTag(face, kCTFontTableHead));
    NSData *b = existing ? CFBridgingRelease(CGFontCopyTableForTag(existing, kCTFontTableHead)) : nil;
    if (existing) CGFontRelease(existing);
    if (![a isEqualToData:b]) {
      NSLog(@"[nucss] The app already uses a different font named %@. Keeping the app font.", name);
      loaded = nil;
    }
  } else if (name && CTFontManagerRegisterGraphicsFont(face, nullptr)) {
    loaded = [UIFont fontWithName:name size:12];
  }
  CGFontRelease(face);
  return loaded.fontName ?: @"";
}
#endif
