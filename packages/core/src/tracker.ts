import { StateTracker } from './StateTracker.nitro'

/**
 * Reports `:active`, `:hover` and `:focus` of the views to the engine, and the window's size,
 * safe area and text size (native: ios/HybridStateTracker.swift).
 */
export const tracker = new StateTracker()
