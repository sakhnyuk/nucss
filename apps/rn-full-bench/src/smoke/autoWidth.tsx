import React from 'react';
import { Text, TouchableOpacity, View } from 'react-native';
import type { SmokeCase } from '../../../rn-bench-shared/smokeRunner';
import type { SmokeContext } from './SmokeStage';

const sizes = [
  { column: 72, padding: 12, leaf: 20, label: 'Send' },
  { column: 85, padding: 9, leaf: 14, label: 'Deposit' },
  { column: 120, padding: 10, leaf: 32, label: 'Withdraw' },
];

export const S8: SmokeCase<SmokeContext> = {
  id: 'S8',
  title: 'Auto-width block icons in TouchableOpacity and View columns',
  async run(ctx, rec) {
    for (const { column, padding, leaf, label } of sizes) {
      const samples = ['implicit', 'flex', 'block'].flatMap((display) =>
        [TouchableOpacity, View].map((Wrapper) => ({
          Wrapper,
          display,
          id: `${column} ${display} ${Wrapper === View ? 'View' : 'TouchableOpacity'}`,
        })),
      );
      await ctx.render(
        <View key={column} style={{ display: 'flex', flexDirection: 'row', flexWrap: 'wrap' }}>
          {samples.map(({ Wrapper, display, id }) => (
            <Wrapper
              key={id}
              className={`smk-column smk-w${column} smk-${display}`}
              onLayout={ctx.onLayout(id)}
            >
              <View className={`smk-icon smk-p${padding}`} onLayout={ctx.onLayout(id + ' icon')}>
                <View style={{ width: leaf, height: leaf, backgroundColor: '#334155' }} onLayout={ctx.onLayout(id + ' leaf')} />
              </View>
              <Text>{label}</Text>
            </Wrapper>
          ))}
        </View>,
      );

      for (const { Wrapper, display, id } of samples) {
        const parent = await ctx.frame(id);
        const icon = await ctx.frame(id + ' icon');
        const square = await ctx.frame(id + ' leaf');
        // TouchableOpacity's Animated.View stays a Yoga flex container. A CSS View
        // with block layout instead stretches its auto-width child to fill the column.
        const size = leaf + 2 * padding;
        const width = Wrapper === View && display !== 'flex' ? column : size;
        rec.px(id + ' column width', parent.width, column);
        if (Wrapper === TouchableOpacity) {
          // The CSS icon is a measured Yoga leaf only under the native wrapper.
          rec.yogaMeasuredSize(id + ' icon width', icon.width, width);
          rec.yogaMeasuredSize(id + ' icon height', icon.height, size);
        } else {
          rec.px(id + ' icon width', icon.width, width);
          rec.px(id + ' icon height', icon.height, size);
        }
        rec.px(id + ' icon x', icon.x, (column - width) / 2);
        rec.px(id + ' leaf x', square.x, padding);
        rec.px(id + ' leaf y', square.y, padding);
        rec.px(id + ' leaf width', square.width, leaf);
        rec.px(id + ' leaf height', square.height, leaf);
      }
    }
  },
};
