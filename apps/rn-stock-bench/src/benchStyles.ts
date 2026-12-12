import { StyleSheet } from 'react-native';
import {
  BENCH_1000_GEOMETRY as G,
  BENCH_1000_PALETTE as P,
} from '../../rn-bench-shared/bench1000Tokens';

function createThemeStyles(palette: typeof P.light | typeof P.dark) {
  return StyleSheet.create({
    root: {
      flex: 1,
      backgroundColor: palette.screenBg,
    },
    scroll: {
      flex: 1,
    },
    header: {
      paddingVertical: 12,
      paddingHorizontal: 16,
      gap: 8,
    },
    btnRow: {
      flexDirection: 'row',
      flexWrap: 'wrap',
      gap: 8,
    },
    btn: {
      backgroundColor: '#2563eb',
      borderRadius: 8,
      paddingVertical: 7,
      paddingHorizontal: 12,
    },
    btnText: {
      color: '#ffffff',
      fontSize: 12,
      fontWeight: '700',
    },
    status: {
      color: palette.subColor,
      fontSize: 12,
    },
    wrap: {
      width: '100%',
    },
    wrapResized: {
      width: G.listResizedWidth,
    },
    list: {
      flexDirection: 'column',
      padding: G.listPadding,
      gap: G.listGap,
    },
    listWide: {
      flexDirection: 'column',
      paddingVertical: G.listPadding,
      paddingHorizontal: G.listWidePaddingHorizontal,
      gap: G.listGap,
    },
    card: {
      flexDirection: 'row',
      alignItems: 'center',
      gap: G.cardGap,
      padding: G.cardPadding,
      backgroundColor: palette.cardBg,
      borderRadius: G.cardRadius,
    },
    cardPadded: {
      flexDirection: 'row',
      alignItems: 'center',
      gap: G.cardGap,
      padding: G.cardPaddedPadding,
      backgroundColor: palette.cardBg,
      borderRadius: G.cardRadius,
    },
    avatar: {
      width: G.avatarSize,
      height: G.avatarSize,
      flexShrink: 0,
      backgroundColor: palette.avatarBg,
      borderRadius: G.avatarRadius,
    },
    col: {
      flexDirection: 'column',
      flex: 1,
      minWidth: 0,
      gap: G.colGap,
    },
    title: {
      fontSize: G.titleFontSize,
      fontWeight: G.titleFontWeight,
      color: palette.titleColor,
    },
    sub: {
      fontSize: G.subFontSize,
      color: palette.subColor,
    },
    badge: {
      width: G.badgeSize,
      height: G.badgeSize,
      flexShrink: 0,
      backgroundColor: palette.badgeBg,
      borderRadius: G.badgeRadius,
    },
  });
}

export const lightBenchStyles = createThemeStyles(P.light);
export const darkBenchStyles = createThemeStyles(P.dark);
