import './docs.css';
import type { ComponentType } from 'react';
import { BlockSizingDoc } from './BlockSizingDoc';
import { ColorsThemingDoc } from './ColorsThemingDoc';
import { ContainerDoc } from './ContainerDoc';
import { GridDoc } from './GridDoc';
import { MasksClipDoc } from './MasksClipDoc';
import { MotionDoc } from './MotionDoc';
import { PaintDoc } from './PaintDoc';
import { SelectorsDoc } from './SelectorsDoc';
import { TransformsDoc } from './TransformsDoc';

export interface DocEntry {
  slug: string;
  title: string;
  group: 'Layout' | 'Paint & Motion' | 'Cascade & Theming';
  summary: string;
  Component: ComponentType;
}

export const DOC_ENTRIES: DocEntry[] = [
  {
    slug: 'grid',
    title: 'CSS Grid',
    group: 'Layout',
    summary: 'grid-template-columns/rows/areas, auto-fill/minmax, fr, spans, order',
    Component: GridDoc,
  },
  {
    slug: 'block-sizing',
    title: 'Block & Sizing',
    group: 'Layout',
    summary: 'margin collapse, display: contents, mixed calc()/clamp(), min/max/fit-content, vw/vh',
    Component: BlockSizingDoc,
  },
  {
    slug: 'container',
    title: '@container & cq*',
    group: 'Layout',
    summary: 'size & style queries, named & nested containers, cqw/cqh units',
    Component: ContainerDoc,
  },
  {
    slug: 'paint',
    title: 'Paint & Gradients',
    group: 'Paint & Motion',
    summary: 'linear/radial/conic/repeating-*, inset & multi shadows, outline-offset, corner-shape',
    Component: PaintDoc,
  },
  {
    slug: 'masks-clip',
    title: 'Masks, Clip & Blend',
    group: 'Paint & Motion',
    summary: 'mask-image/mask-composite, clip-path (iOS), mix-blend-mode, filter, pointer-events',
    Component: MasksClipDoc,
  },
  {
    slug: 'transforms',
    title: 'Transforms & 3D',
    group: 'Paint & Motion',
    summary: 'translate/rotate/scale, transform-origin, 3D perspective & rotateY flip',
    Component: TransformsDoc,
  },
  {
    slug: 'motion',
    title: 'Motion',
    group: 'Paint & Motion',
    summary: 'transition, @keyframes, @starting-style, allow-discrete, -nuc-spring(), resetMotion()',
    Component: MotionDoc,
  },
  {
    slug: 'selectors',
    title: 'Selectors & Cascade',
    group: 'Cascade & Theming',
    summary: ':has(), :nth-child(), :is()/:not(), :checked/:invalid, @layer, !important vs inline',
    Component: SelectorsDoc,
  },
  {
    slug: 'colors-theming',
    title: 'Colors & Theming',
    group: 'Cascade & Theming',
    summary: 'light-dark(), oklch(), color-mix(), 26 platform roles, .light/.dark, useCSSVariable',
    Component: ColorsThemingDoc,
  },
];

export function findDocEntry(slug: string | undefined): DocEntry {
  return DOC_ENTRIES.find((d) => d.slug === slug) ?? DOC_ENTRIES[0]!;
}
