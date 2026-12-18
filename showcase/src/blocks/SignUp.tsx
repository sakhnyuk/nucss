// A form made of the kit: fields with labels, a choice, consent, and validation shown the web's way — an invalid
// field says so with `aria-invalid`, and CSS paints it (`aria-invalid:border-destructive`), which applies once views
// have attributes; the error text under the field is React's.
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button } from '../kit/button'
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '../kit/card'
import { Checkbox, RadioGroup, RadioGroupItem } from '../kit/checkbox'
import { Input } from '../kit/input'
import { Label } from '../kit/label'

function Field({ label, error, children }: { label: string; error?: string; children: React.ReactNode }) {
  return (
    <View className="flex flex-col gap-2">
      <Label>{label}</Label>
      {children}
      {error === undefined ? null : <Text className="text-sm text-destructive">{error}</Text>}
    </View>
  )
}

export function SignUp() {
  const [name, setName] = useState('')
  const [email, setEmail] = useState('')
  const [terms, setTerms] = useState(false)
  const [submitted, setSubmitted] = useState(false)
  const errors = {
    name: name.trim() === '' ? 'Enter your name.' : undefined,
    email: /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email) ? undefined : 'Enter an email address like m@example.com.',
    terms: terms ? undefined : 'Accept the terms to continue.',
  }
  const show = (error: string | undefined) => (submitted ? error : undefined)
  return (
    <Card>
      <CardHeader>
        <CardTitle className="text-xl">Create an account</CardTitle>
        <CardDescription>Enter your details below to create your account.</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-5">
        <Field label="Name" error={show(errors.name)}>
          <Input placeholder="Pedro Duarte" aria-invalid={show(errors.name) !== undefined || undefined} onTextChanged={(c) => setName(c.text)} />
        </Field>
        <Field label="Email" error={show(errors.email)}>
          <Input placeholder="m@example.com" aria-invalid={show(errors.email) !== undefined || undefined} onTextChanged={(c) => setEmail(c.text)} />
        </Field>
        <Field label="Plan">
          <RadioGroup defaultValue="free">
            <View className="flex flex-row items-center gap-3">
              <RadioGroupItem value="free" />
              <Label>Free</Label>
            </View>
            <View className="flex flex-row items-center gap-3">
              <RadioGroupItem value="pro" />
              <Label>Pro, $10 a month</Label>
            </View>
          </RadioGroup>
        </Field>
        <View className="flex flex-col gap-2">
          <View className="flex flex-row items-center gap-3">
            <Checkbox checked={terms} onCheckedChange={setTerms} invalid={show(errors.terms) !== undefined} />
            <Label>I accept the terms and conditions</Label>
          </View>
          {show(errors.terms) === undefined ? null : <Text className="text-sm text-destructive">{errors.terms}</Text>}
        </View>
      </CardContent>
      <CardFooter className="flex-col gap-2">
        <Button className="w-full" onPress={() => setSubmitted(true)}>Create account</Button>
        {submitted && Object.values(errors).every((e) => e === undefined) ? (
          <Text className="text-sm text-muted-foreground">{`Welcome, ${name.trim()}.`}</Text>
        ) : null}
      </CardFooter>
    </Card>
  )
}
