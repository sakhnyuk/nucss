// The Mail app's rows (showcase/src/blocks/mail/parts.tsx) read back from the platform's views: an unread
// conversation has a dot and a semibold sender and subject, a read one neither; the preview is two lines at most
// (`line-clamp-2`), whatever the length of the message.
import { describe, expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { fromNative, nativeFrame, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'
import { generateMail } from '../../../showcase/src/blocks/mail/data'
import { ThreadRow } from '../../../showcase/src/blocks/mail/parts'
import { threadsIn } from '../../../showcase/src/blocks/mail/store'

const probe = new CssProbe()
const NOW = new Date(2025, 11, 5, 14, 0).getTime()

/** Every text under a view, depth first. */
function texts(v: NativeView, out: NativeView[] = []): NativeView[] {
  if (v.text !== undefined) out.push(v)
  for (const c of v.children ?? []) texts(c, out)
  return out
}

describe('mail rows', () => {
  it('unread: a dot and semibold; read: no dot, regular; the preview at most two lines', async () => {
    const inbox = threadsIn(generateMail(NOW), 'inbox')
    const unread = inbox.find((t) => t.unread)!
    // A read conversation whose message is long enough for four lines and more.
    const first = inbox.find((t) => !t.unread)!
    const read = { ...first, latest: { ...first.latest, body: first.latest.body.repeat(4) } }
    let root: unknown
    await render(
      <View className="light flex w-[390px] flex-col bg-background text-foreground" ref={(r: unknown) => { root = r }}>
        <ThreadRow summary={unread} mailbox="inbox" now={NOW} onPress={() => {}} />
        <ThreadRow summary={read} mailbox="inbox" now={NOW} onPress={() => {}} />
      </View>,
    )
    await waitFor(() => expect(root).toBeDefined())
    const [unreadRow, readRow] = (JSON.parse(probe.read(root as never)) as NativeView).children!
    const weight = (v: NativeView) => (fromNative(v, true)['font-weight'] as { value: number } | undefined)?.value
    // A row's texts: the avatar's initials, the sender, the time, the subject, the preview, then its chips.
    const [, uSender, , uSubject, uPreview] = texts(unreadRow!)
    const [, rSender, , rSubject, rPreview] = texts(readRow!)
    expect([weight(uSender!), weight(uSubject!)]).toEqual([600, 600])
    expect([weight(rSender!), weight(rSubject!)]).toEqual([400, 400])
    // The dot is the first column's only child; a read row's column is empty.
    expect(unreadRow!.children![0]!.children ?? []).toHaveLength(1)
    expect(readRow!.children![0]!.children ?? []).toHaveLength(0)
    // Two lines at most: the long preview stops at about twice the one-line subject of the same size.
    const line = nativeFrame(rSubject!)[3]
    const height = nativeFrame(rPreview!)[3]
    expect([height > line * 1.5, height < line * 2.5]).toEqual([true, true])
  })
})
