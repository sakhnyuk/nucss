import React from 'react'
import {View} from 'react-native'
import {withCss} from '@PROFILE@'

type Host = React.ElementRef<typeof View>
type Required = {name: string}
const Wrapped = withCss(React.forwardRef<Host, Required>((props, ref) =>
  <View ref={ref} testID={props.name} />
))
const Plain = withCss(({name}: Required) => <View testID={name} />)
const view = React.createRef<Host>()
const Instances = <>
  <Wrapped ref={view} className="sample" name="one" />
  <Wrapped ref={host => { host?.measure(() => {}) }} name="two" />
  {React.createElement(Wrapped, {name: 'three', ref: view, className: 'sample'})}
  <Plain name="four" className="sample" />
</>
export {Instances}
