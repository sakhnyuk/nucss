// shadcn/ui's Input and Textarea on NitroUI's text field. The border, radius and shadow are the field's own box;
// `focus-visible:` rings are box shadows, as on the web; `placeholder:` styles the placeholder (`::placeholder`);
// `disabled` and `readOnly` as on the web (`disabled:opacity-50`).
import { TextInput, type TextInputProps } from '@nucss/nitro-ui'
import { cn } from './cn'

const field =
  'w-full min-w-0 rounded-md border border-input bg-transparent px-3 text-base text-foreground shadow-xs placeholder:text-muted-foreground transition-[color,box-shadow] focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-destructive/20 dark:bg-input/30'

export function Input({ className, ...props }: Omit<TextInputProps, 'multiline'>) {
  return <TextInput className={cn(field, 'h-11 py-1', className)} {...props} />
}

export function Textarea({ className, ...props }: Omit<TextInputProps, 'multiline'>) {
  return <TextInput multiline className={cn(field, 'min-h-24 py-2', className)} {...props} />
}
