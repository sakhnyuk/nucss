import React, { createRef } from 'react';
import { Dimensions, Modal, Pressable, StyleSheet, View } from 'react-native';
import { settle, waitUntil, type SmokeCase } from '../../../rn-bench-shared/smokeRunner';
import type { Frame, SmokeContext } from './SmokeStage';

export const S9: SmokeCase<SmokeContext> = {
  id: 'S9',
  title: 'A reopened Modal keeps its own viewport when the opener changes padding',
  async run(ctx, rec) {
    const window = Dimensions.get('window');
    const seen = new Set<number>();
    let viewport: Frame | undefined;
    // First measure a plain RN Modal directly under the root. The same presentation
    // and system bars give us the usable area, including any platform-specific insets.
    for (const paddingTop of [null, 0, 62, 120]) {
      const id = paddingTop === null ? 'root' : 'padding ' + paddingTop;
      const content = createRef<React.ComponentRef<typeof View>>();
      let shown = false;
      let dismissed = false;
      const scene = (visible: boolean) => {
        const modal = (
          <Modal
            transparent
            visible={visible}
            animationType="none"
            onRequestClose={() => {}}
            onShow={() => { shown = true; }}
            onDismiss={() => { dismissed = true; }}
            className={paddingTop === null ? undefined : 'smk-center'}
            style={paddingTop === null ? { alignItems: 'center', justifyContent: 'center' } : undefined}
          >
            <View
              ref={content}
              collapsable={false}
              style={{ ...StyleSheet.absoluteFill, backgroundColor: '#fef3c7' }}
              onLayout={ctx.onLayout(id + ' viewport')}
            />
            <Pressable style={{ width: 160, height: 44, backgroundColor: '#0067ce' }} onLayout={ctx.onLayout(id + ' button')} />
          </Modal>
        );
        if (paddingTop === null) return modal;
        return (
          <View style={{ flex: 1, paddingTop, alignItems: 'center', gap: 12 }}>
            <View key={id} style={{ width: 12, height: 12 }} onLayout={ctx.onLayout(id + ' opener')} />
            {modal}
          </View>
        );
      };

      await ctx.renderScreen(scene(true));
      await waitUntil(id + ' shown', () => shown && ctx.tag(content) > 0);
      const tag = ctx.tag(content);
      rec.check(id + ' new modal content', !seen.has(tag), 'new tag', tag);
      seen.add(tag);
      if (paddingTop !== null) rec.px(id + ' opener y', (await ctx.frame(id + ' opener')).y, paddingTop);
      const positive = (f: Frame) => f.width > 0 && f.height > 0;
      await ctx.frame(id + ' viewport', positive);
      await ctx.frame(id + ' button', positive);
      await settle();
      const area = await ctx.frame(id + ' viewport');
      const button = await ctx.frame(id + ' button');
      viewport ??= area;
      rec.px(id + ' window width', Dimensions.get('window').width, window.width);
      rec.px(id + ' window height', Dimensions.get('window').height, window.height);
      // A clipped content view can still center the button perfectly inside itself.
      rec.px(id + ' viewport width', area.width, viewport.width);
      rec.px(id + ' viewport height', area.height, viewport.height);
      rec.px(id + ' button width', button.width, 160);
      rec.px(id + ' button height', button.height, 44);
      rec.px(id + ' center x', button.x + button.width / 2, viewport.x + viewport.width / 2);
      rec.px(id + ' center y', button.y + button.height / 2, viewport.y + viewport.height / 2);

      await ctx.renderScreen(scene(false));
      await waitUntil(id + ' closed', () => content.current === null && (ctx.platform === 'android' || dismissed));
    }
  },
};
