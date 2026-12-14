// Replace @PROFILE@ with the single public package installed in the test app.
import React from 'react'
import {View} from 'react-native'
import {withCss} from '@PROFILE@'

const Stock = withCss(View)
type Host = React.ElementRef<typeof View>

export function Sample() {
  const view = React.useRef<Host>(null)
  const callback = (host: Host | null) => { host?.measure(() => {}) }
  return <>
    {React.createElement(View, {ref: view, testID: 'control'})}
    {React.createElement(Stock, {ref: view, className: 'sample'})}
    {React.createElement(Stock, {ref: callback, className: 'sample'})}
    <Stock ref={view} className="sample" />
    <Stock ref={callback} className="sample" />
  </>
}
