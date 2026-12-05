// shadcn's `cn()`: clsx joins conditional classes, tailwind-merge drops the earlier of two classes that set the same
// property (`px-2 px-4` → `px-4`), so a caller's `className` overrides a component's own.
import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

// The platform's text roles of @nucss/tailwind (`text-body`, `text-headline`, …) are font sizes, not colors:
// told so, tailwind-merge keeps `text-body text-primary` both.
const merge = extendTailwindMerge({
  extend: {
    classGroups: {
      'font-size': [{ text: ['large-title', 'title', 'title2', 'title3', 'headline', 'subheadline', 'body', 'callout', 'footnote', 'caption', 'caption2'] }],
    },
  },
})

export function cn(...inputs: ClassValue[]): string {
  return merge(clsx(inputs))
}
