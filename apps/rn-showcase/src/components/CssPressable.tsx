import React, { useCallback, useEffect, useMemo, useRef } from 'react';
import type { AccessibilityActionEvent, GestureResponderEvent } from 'react-native';
import { CssView, type CssViewProps } from '@nucss/rn';

const TOUCH_SLOP = 10;
const LONG_PRESS_DELAY_MS = 450;

export interface CssPressableProps extends CssViewProps {
  onPress?: () => void;
  onLongPress?: () => void;
  disabled?: boolean;
}

/**
 * Single-node interactive `<CssView>` that preserves Taffy islands, `CssPaint`, `@container`,
 * and native `:active` styling while remaining scroll-safe inside `ScrollView` and `FlatList`.
 */
export function CssPressable({
  onPress,
  onLongPress,
  disabled = false,
  accessible = true,
  accessibilityRole = 'button',
  accessibilityState,
  accessibilityActions,
  onAccessibilityAction,
  onStartShouldSetResponder,
  onResponderTerminationRequest,
  onResponderGrant,
  onResponderMove,
  onResponderTerminate,
  onResponderRelease,
  ...rest
}: CssPressableProps) {
  const startPointRef = useRef<{ x: number; y: number } | null>(null);
  const cancelledRef = useRef(false);
  const longPressFiredRef = useRef(false);
  const longPressTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const clearLongPressTimer = useCallback(() => {
    if (longPressTimerRef.current !== null) {
      clearTimeout(longPressTimerRef.current);
      longPressTimerRef.current = null;
    }
  }, []);

  useEffect(() => clearLongPressTimer, [clearLongPressTimer]);

  const handleStartShouldSetResponder = useCallback(
    (event: GestureResponderEvent) => {
      if (disabled) return false;
      return onStartShouldSetResponder !== undefined ? onStartShouldSetResponder(event) : true;
    },
    [disabled, onStartShouldSetResponder],
  );

  const handleTerminationRequest = useCallback(
    (event: GestureResponderEvent) =>
      onResponderTerminationRequest !== undefined ? onResponderTerminationRequest(event) : true,
    [onResponderTerminationRequest],
  );

  const handleGrant = useCallback(
    (event: GestureResponderEvent) => {
      if (disabled) return;
      startPointRef.current = {
        x: event.nativeEvent.pageX,
        y: event.nativeEvent.pageY,
      };
      cancelledRef.current = false;
      longPressFiredRef.current = false;
      clearLongPressTimer();
      if (onLongPress !== undefined) {
        longPressTimerRef.current = setTimeout(() => {
          longPressTimerRef.current = null;
          if (!cancelledRef.current && !disabled) {
            longPressFiredRef.current = true;
            onLongPress();
          }
        }, LONG_PRESS_DELAY_MS);
      }
      onResponderGrant?.(event);
    },
    [disabled, onLongPress, clearLongPressTimer, onResponderGrant],
  );

  const handleMove = useCallback(
    (event: GestureResponderEvent) => {
      const start = startPointRef.current;
      if (start !== null && !cancelledRef.current) {
        const dx = event.nativeEvent.pageX - start.x;
        const dy = event.nativeEvent.pageY - start.y;
        if (dx * dx + dy * dy > TOUCH_SLOP * TOUCH_SLOP) {
          cancelledRef.current = true;
          clearLongPressTimer();
        }
      }
      onResponderMove?.(event);
    },
    [clearLongPressTimer, onResponderMove],
  );

  const handleTerminate = useCallback(
    (event: GestureResponderEvent) => {
      cancelledRef.current = true;
      startPointRef.current = null;
      clearLongPressTimer();
      onResponderTerminate?.(event);
    },
    [clearLongPressTimer, onResponderTerminate],
  );

  const handleRelease = useCallback(
    (event: GestureResponderEvent) => {
      clearLongPressTimer();
      const shouldFire = !disabled && !cancelledRef.current && !longPressFiredRef.current;
      startPointRef.current = null;
      cancelledRef.current = false;
      longPressFiredRef.current = false;
      if (shouldFire) {
        onPress?.();
      }
      onResponderRelease?.(event);
    },
    [disabled, onPress, clearLongPressTimer, onResponderRelease],
  );

  const mergedAccessibilityActions = useMemo(() => {
    const base = accessibilityActions ?? [];
    if (base.some((a) => a.name === 'activate')) {
      return base;
    }
    return [{ name: 'activate' }, ...base];
  }, [accessibilityActions]);

  const handleAccessibilityAction = useCallback(
    (event: AccessibilityActionEvent) => {
      if (event.nativeEvent.actionName === 'activate' && !disabled) {
        onPress?.();
      }
      onAccessibilityAction?.(event);
    },
    [disabled, onPress, onAccessibilityAction],
  );

  const mergedAccessibilityState = disabled
    ? { ...accessibilityState, disabled: true }
    : accessibilityState;

  return (
    <CssView
      {...rest}
      accessible={accessible}
      accessibilityRole={accessibilityRole}
      accessibilityState={mergedAccessibilityState}
      accessibilityActions={mergedAccessibilityActions}
      onAccessibilityAction={handleAccessibilityAction}
      aria-disabled={disabled ? true : undefined}
      data-disabled={disabled ? '' : undefined}
      onStartShouldSetResponder={handleStartShouldSetResponder}
      onResponderTerminationRequest={handleTerminationRequest}
      onResponderGrant={handleGrant}
      onResponderMove={handleMove}
      onResponderTerminate={handleTerminate}
      onResponderRelease={handleRelease}
    />
  );
}
