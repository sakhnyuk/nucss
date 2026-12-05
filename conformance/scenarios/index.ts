import type { Scenario } from '../lib/types'
import { checklistScenarios } from './checklist'
import { homeScenarios } from './home-list'
import { x3Scenarios } from './x3-idioms'

export const allScenarios: Scenario[] = [...x3Scenarios, ...checklistScenarios, ...homeScenarios]
