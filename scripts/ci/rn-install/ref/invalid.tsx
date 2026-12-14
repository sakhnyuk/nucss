// Compile separately. Each of the two wrapped View calls must reject its ref.
import React from 'react'
import {View} from 'react-native'
import {withCss} from '@PROFILE@'

const Stock = withCss(View)
const unrelated = React.createRef<number>()
const nested = React.createRef<React.Ref<React.ElementRef<typeof View>>>()
React.createElement(Stock, {ref: unrelated, className: 'sample'})
React.createElement(Stock, {ref: nested, className: 'sample'})
