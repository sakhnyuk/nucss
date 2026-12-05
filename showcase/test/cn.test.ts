import { expect, test } from 'bun:test'
import { cn } from '../src/kit/cn'

test('a later class of the same property wins', () => {
  expect(cn('px-2 py-1 bg-primary', 'px-4', false && 'hidden', 'bg-destructive')).toBe('py-1 px-4 bg-destructive')
})

test('platform text roles are sizes, kept beside a color', () => {
  expect(cn('text-body text-foreground')).toBe('text-body text-foreground')
  expect(cn('text-sm', 'text-headline')).toBe('text-headline')
})

test('theme tokens are colors', () => {
  expect(cn('text-muted-foreground', 'text-primary-foreground')).toBe('text-primary-foreground')
  expect(cn('rounded-md', 'rounded-lg')).toBe('rounded-lg')
})
