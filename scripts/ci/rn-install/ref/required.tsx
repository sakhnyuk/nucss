import React from 'react'
import {View} from 'react-native'
import {withCss} from '@PROFILE@'

type Host = React.ElementRef<typeof View>
const Wrapped = withCss(React.forwardRef<Host, {name: string}>((props, ref) =>
  <View ref={ref} testID={props.name} />
))
const Plain = withCss(({name}: {name: string}) => <View testID={name} />)
const a = <Wrapped className="no-name" />
const b = <Wrapped name="wrong" ref={React.createRef<number>()} />
const c = <Plain className="no-name" />
