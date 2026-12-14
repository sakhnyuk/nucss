import React, {useRef, useState} from 'react'
import {Image, Modal, PixelRatio, ScrollView, Text, TextInput, View} from 'react-native'
import {setColorScheme, withCss} from '@PROFILE@'

const Stock = withCss(View)
const colors = ['red', 'blue', 'green'] as const
const sample = {width: 64, height: 24}
const row = {flexDirection: 'row' as const, display: 'flex' as const}
const blue = {...sample, backgroundColor: 'blue'}
const red = {...sample, backgroundColor: 'red'}

function Button({label, press}: {label: string, press: () => void}) {
  return <Text className="button" onPress={press}>{label}</Text>
}

// Also present on cold start. Nothing here schedules another render on layout.
export function Cold() {
  const [revision, mount] = useState(0)
  const [changed, change] = useState(false)
  const [visible, show] = useState(true)
  const ref = useRef<React.ElementRef<typeof View>>(null)
  const css = changed ? 'force-green' : 'force-blue'
  return <>
    <View style={row} key={revision}>
      <View style={changed ? {...sample, backgroundColor: 'green'} : blue} />
      <Stock ref={ref} testID="stock" className={css} style={red} />
      <View testID="jsx" className={css} style={red} />
      <React.Activity mode={visible ? 'visible' : 'hidden'}>
        <Stock className={css} testID="activity" style={red} />
      </React.Activity>
    </View>
    <Text>Revision {revision} · {css} · {PixelRatio.get()}x</Text>
    <View style={row}>
      <Button label="Remount" press={() => mount(revision + 1)} />
      <Button label="Color" press={() => change(!changed)} />
      <Button label="Activity" press={() => show(!visible)} />
    </View>
  </>
}

function Reset() {
  const [css, apply] = useState(true)
  const [inline, color] = useState<typeof colors[number] | undefined>('red')
  const [alpha, fade] = useState(.30)
  const [label, rename] = useState(0)
  const [child, insert] = useState(false)
  const props = {accessibilityLabel: 'revision ' + label, children: child ? <View style={{width: 2, height: 2}}/> : null}
  const fill = {className: css ? 'force-blue keep' : 'keep', style: {...sample, backgroundColor: inline}, ...props}
  const opacity = {className: css ? 'opaque' : undefined, style: {...blue, opacity: alpha}, ...props}
  return <View style={{backgroundColor: 'white'}}>
    <View style={row}>
      <Stock testID="reset-stock" {...fill} />
      <View testID="reset-jsx" {...fill} />
      <View style={{...sample, backgroundColor: 'white'}} />
    </View>
    <View style={row}>
      <View style={{...blue, opacity: .30}} />
      <Stock testID="alpha-stock" {...opacity} />
      <View testID="alpha-jsx" {...opacity} />
      <View style={{...blue, opacity: .65}} />
    </View>
    <Text>Label {label} · children {String(child)}</Text>
    <Button label="Initial" press={() => { apply(true); color('red'); fade(.30); insert(false) }} />
    <Button label="Remove inline" press={() => color(undefined)} />
    <Button label="Remove class" press={() => apply(false)} />
    <Button label="Remove both" press={() => { apply(false); color(undefined) }} />
    <Button label="Remove class + blue + .65" press={() => { apply(false); color('blue'); fade(.65) }} />
    <Button label="Remove class + green" press={() => { apply(false); color('green') }} />
    <Button label="Label only" press={() => rename(label + 1)} />
    <Button label="Children only" press={() => insert(!child)} />
  </View>
}

const Delay = React.memo(function Delay() {
  const until = Date.now() + 100
  while (Date.now() < until) { /* allow Android to preallocate the preceding views */ }
  return null
})

const noop = () => {}
const variants = [{}, {onLayout: noop}, {testID: 'early'}, {collapsable: false},
  {testID: 'layout', onLayout: noop}, {nativeID: 'native'}]
function Mount() {
  const [key, mount] = useState(0)
  const [step, change] = useState(1)
  const [child, insert] = useState(false)
  const [count, bump] = useState(0)
  const [present, toggle] = useState(true)
  const name = [undefined, 'force-blue', 'force-green'][step]
  return <>
    <View style={row} key={key}>
      {present && variants.map((props, i) => <View style={{width: 36, height: 28}} className={name} key={i} {...props}>
        {child && <Text>{i}</Text>}
      </View>)}
      {present && <Delay key={key} />}
    </View>
    <Text>{key} · {name ?? 'no class'} · {count}</Text>
    <Button label="Mount six" press={() => mount(key + 1)} />
    <Button label="Blue" press={() => change(1)} />
    <Button label="Green" press={() => change(2)} />
    <Button label="No class" press={() => change(0)} />
    <Button label="Children" press={() => insert(!child)} />
    <Button label="Green and children" press={() => { change(2); insert(!child) }} />
    <Button label="Remove or insert" press={() => toggle(!present)} />
    <Button label="Unrelated update" press={() => bump(count + 1)} />
    <View className="bounded">
      <ScrollView removeClippedSubviews nestedScrollEnabled>
        <View style={{height: 180}} />
        <Stock className="force-blue" style={red} testID="clipped" onLayout={() => console.log('clipped mounted')} />
      </ScrollView>
    </View>
  </>
}

const selection = [undefined, 'auto', 'none', 'text', 'all', 'force-none', 'force-text', 'force-auto',
  'inherit-choice', 'initial-choice', 'unset-choice', 'fallback', 'missing', 'invalid', 'existing', 'contain']
const shadow = [undefined, 'shadow', 'shadow-list', 'shadow-none', 'shadow-important', 'shadow-variable']
const middle = [undefined, 'text']
const parent = [undefined, 'none', 'all', 'text']
const decoration = ['dashed', 'unsupported', 'supported']
const style = {textShadowColor: 'purple', textShadowOffset: {width: -4, height: -3}, textShadowRadius: 2}
function Paragraphs() {
  const [p, outer] = useState(0)
  const [m, inner] = useState(0)
  const [s, select] = useState(0)
  const [t, shade] = useState(0)
  const [d, decorate] = useState(0)
  const [inherited, inherit] = useState(true)
  const [inline, override] = useState(true)
  const [modal, show] = useState(false)
  const [swap, flip] = useState(false)
  const paragraph = <View className={parent[p]}><View className={middle[m]}>
    <Text>Default selection</Text>
    <Text className={selection[s]}>Choose this paragraph <Text>and span</Text></Text>
    <Text selectable className={selection[s]}>Initially selectable</Text>
    <Text selectable={false} className={selection[s]}>Initially disabled</Text>
    {[0, 1].map(i => <Text key={i} className={i === Number(swap) ? selection[s] : undefined}>Row {i + Number(swap) * 2}</Text>)}
  </View></View>
  const cycle = <Button label={'Select · ' + selection[s]} press={() => select((s + 1) % selection.length)} />
  return <>
    {paragraph}
    {cycle}
    <Button label={'Parent · ' + parent[p]} press={() => outer((p + 1) % parent.length)} />
    <Button label={'Middle · ' + middle[m]} press={() => inner(1 - m)} />
    <Button label="Reuse" press={() => flip(!swap)} />
    <Button label="Paragraph modal" press={() => show(true)} />
    <Modal visible={modal} onRequestClose={() => show(false)}>
      <View style={{marginTop: 90}}>{paragraph}{cycle}<Button label="Close" press={() => show(false)} /></View>
    </Modal>
    <View className={inherited ? 'inherited' : undefined}>
      <Text className={shadow[t]}>Shadow and list</Text>
      <Text className={shadow[t]} style={inline ? style : undefined}>Inline shadow</Text>
      <Text className="shadow-important" style={style}>Important at mount</Text>
    </View>
    <Button label={'Shadow · ' + shadow[t]} press={() => shade((t + 1) % shadow.length)} />
    <Button label="Inline shadow" press={() => override(!inline)} />
    <Button label="Parent shadow" press={() => inherit(!inherited)} />
    <Text className={decoration[d]}>Decoration</Text>
    <Text style={{textDecorationLine:'underline', textDecorationStyle:'dashed', textDecorationColor:'red'}}>Native decoration</Text>
    <Button label="Decoration" press={() => decorate((d + 1) % decoration.length)} />
    <TextInput className="hint" placeholder="Colored placeholder" />
  </>
}

const backgrounds = ['', 'gradient', 'missing-url', 'url-clear', 'url-blue', 'var-gradient', 'var-blue', 'var-clear']
function Layout() {
  const [bg, change] = useState(0)
  const [step, cycle] = useState(0)
  const [rtl, flip] = useState(false)
  const gap = [9, 0, undefined][step]
  const children = <><View style={{...blue, height: 26}}/><View style={{...red, height: 26}}/></>
  return <>
    <View className={'paint ' + backgrounds[bg]} />
    <View className={'paint ' + backgrounds[bg]} style={{backgroundColor: 'purple'}} />
    <Button label={'Background · ' + backgrounds[bg]} press={() => change((bg + 1) % backgrounds.length)} />
    <View className="columns">{children}</View>
    <View className="hi" style={blue} />
    {[undefined, 'axis', 'block'].map(name => <View key={String(name)} className={name}
      style={gap === undefined ? undefined : {gap}}>{children}</View>)}
    <Button label={'Gap · ' + gap} press={() => cycle((step + 1) % 3)} />
    <View className={rtl ? 'rtl' : undefined}>
      {['border-hairline', 'border-t-hairline', 'border-r-hairline', 'border-b-hairline', 'border-l-hairline',
        'border-x-hairline', 'border-y-hairline', 'border-s-hairline', 'border-e-hairline', 'border-hairline border-dashed']
        .map(name => <View style={{width: 100, height: 14, borderColor: 'blue', margin: 2}} className={name} key={name} />)}
    </View>
    <Button label="Direction" press={() => flip(!rtl)} />
  </>
}

const pages = {Reset, Mount, Paragraphs, Layout}
export function Checks() {
  const [page, choose] = useState<keyof typeof pages>()
  const [hits, tap] = useState(0)
  const [dark, theme] = useState(false)
  const [faded, fade] = useState(false)
  const [instance] = useState(() => String(Date.now()))
  const Screen = page && pages[page]
  return <>
    <Text onPress={() => tap(hits + 1)} className="button hot">Hits {hits} · {instance}</Text>
    <Text className="theme" onPress={() => { setColorScheme(dark ? 'light' : 'dark'); theme(!dark) }}>Change theme</Text>
    <View className="w-[73px] h-[19px] bg-[#d70090]" testID="utility" />
    <View testID="unstyled" />
    <View className={faded ? 'motion faded' : 'motion'} />
    <Button label="Motion" press={() => fade(!faded)} />
    <Image source={{uri:'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/lfoAAAAASUVORK5CYII='}} className="base" />
    {(Object.keys(pages) as (keyof typeof pages)[]).map(key =>
      <Button key={key} label={key} press={() => choose(key)} />)}
    {Screen && <Screen />}
  </>
}
