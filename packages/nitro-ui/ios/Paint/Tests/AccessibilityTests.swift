// Pure unit tests for iOS accessibility resolution (`AccessibilitySpec.swift`).
// Platform-independent. Compiled only with `-D CSS_PAINT_TESTS`.

#if CSS_PAINT_TESTS
import Foundation
import Testing
@testable import NitroCss

private let containerDefaults = AccessibilityDefaults(
  isElement: false, traits: [],
  elementsHidden: false, viewIsModal: false, containerType: .none
)

private let textDefaults = AccessibilityDefaults(
  isElement: true, traits: [.staticText],
  elementsHidden: false, viewIsModal: false, containerType: .none
)

private let imageDefaults = AccessibilityDefaults(
  isElement: false, traits: [.image],
  elementsHidden: false, viewIsModal: false, containerType: .none
)

private let inputDefaults = AccessibilityDefaults(
  isElement: true, traits: [],
  elementsHidden: false, viewIsModal: false, containerType: .none
)

@Suite("iOS AccessibilitySpec")
struct AccessibilityTests {
  @Test func widgetRolesMapTraitsAndElementFlag() {
    let cases: [(String, A11yTraits)] = [
      ("button", [.button]),
      ("BUTTON", [.button]),
      ("link", [.link]),
      ("heading", [.header]),
      ("header", [.header]),
      ("img", [.image]),
      ("image", [.image]),
      ("checkbox", [.button]),
      ("switch", [.button]),
      ("radio", [.button]),
      ("tab", [.button]),
      ("progressbar", [.updatesFrequently]),
      ("slider", [.adjustable]),
      ("spinbutton", [.adjustable]),
      ("searchbox", [.searchField]),
      ("summary", [.summaryElement]),
      ("timer", [.updatesFrequently]),
      ("combobox", [.button]),
      ("menuitem", [.button]),
      ("menuitemcheckbox", [.button]),
      ("menuitemradio", [.button]),
      ("option", [.button]),
    ]
    for (role, expectedTraits) in cases {
      var m = AccessibilityModel()
      m.set(.role, value: role)
      let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
      #expect(r.isElement == true, "role=\(role)")
      #expect(r.traits == expectedTraits, "role=\(role)")
      #expect(r.elementsHidden == false, "role=\(role)")
    }
  }

  @Test func containerAndLandmarkRoles() {
    var tablist = AccessibilityModel()
    tablist.set(.role, value: "tablist")
    let rTablist = tablist.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
    #expect(rTablist.isElement == false)
    #expect(rTablist.traits == [.tabBar])
    #expect(rTablist.containerType == .list)

    for landmark in ["navigation", "main", "banner", "contentinfo", "complementary", "search", "region", "form"] {
      var m = AccessibilityModel()
      m.set(.role, value: landmark)
      let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
      #expect(r.isElement == false, "role=\(landmark)")
      #expect(r.containerType == .landmark, "role=\(landmark)")
    }

    for listRole in ["list", "menu", "menubar", "listbox", "tree"] {
      var m = AccessibilityModel()
      m.set(.role, value: listRole)
      let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
      #expect(r.isElement == false)
      #expect(r.containerType == .list)
    }

    for groupRole in ["group", "radiogroup", "toolbar", "dialog", "alertdialog", "tabpanel", "article", "feed", "listitem", "treeitem"] {
      var m = AccessibilityModel()
      m.set(.role, value: groupRole)
      let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
      #expect(r.isElement == false)
      #expect(r.containerType == .semanticGroup)
      #expect(r.viewIsModal == false)
    }

    for tableRole in ["table", "grid"] {
      var m = AccessibilityModel()
      m.set(.role, value: tableRole)
      let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
      #expect(r.isElement == false)
      #expect(r.containerType == .dataTable)
    }
  }

  @Test func noneAndPresentationStripSemanticsWithoutHidingChildrenOrText() {
    for role in ["none", "presentation"] {
      var m = AccessibilityModel()
      m.set(.role, value: role)

      // On containers/images, role="none"/"presentation" strips element & role semantics without hiding children.
      let rc = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
      #expect(rc.isElement == false)
      #expect(rc.traits == [])
      #expect(rc.overridesTraits == true)
      #expect(rc.containerType == .none)
      #expect(rc.elementsHidden == false)

      let ri = m.resolve(kind: .image, defaults: imageDefaults, hasAccessibleChild: false)
      #expect(ri.isElement == false)
      #expect(ri.traits == [])
      #expect(ri.overridesTraits == true)

      // On Text, role="none"/"presentation" strips extra role traits while keeping text itself accessible.
      let rt = m.resolve(kind: .text, defaults: textDefaults, hasAccessibleChild: false)
      #expect(rt.isElement == true)
      #expect(rt.traits == [.staticText])
      #expect(rt.overridesIsElement == false)
      #expect(rt.overridesTraits == false)
      #expect(rt.elementsHidden == false)
    }
  }

  @Test func buttonDisabledAndSelectedStates() {
    var m = AccessibilityModel()
    m.set(.role, value: "button")
    m.set(.disabled, value: "true")
    m.set(.selected, value: "true")
    let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(r.isElement == true)
    #expect(r.traits == [.button, .notEnabled, .selected])

    // Clearing disabled while aria-disabled stays true keeps .notEnabled.
    m.set(.ariaDisabled, value: "true")
    m.set(.disabled, value: nil)
    let r2 = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(r2.traits.contains(.notEnabled))

    m.set(.ariaDisabled, value: "false")
    let r3 = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(!r3.traits.contains(.notEnabled))
  }

  @Test func checkedSwitchAndCheckboxValues() {
    var sw = AccessibilityModel()
    sw.set(.role, value: "switch")
    sw.set(.checked, value: "true")
    #expect(sw.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false).value == "1")
    sw.set(.checked, value: "false")
    #expect(sw.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false).value == "0")

    var cb = AccessibilityModel()
    cb.set(.role, value: "checkbox")
    cb.set(.checked, value: "mixed")
    #expect(cb.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false).value == "mixed")
    cb.set(.checked, value: "true")
    #expect(cb.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false).value == "checked")
  }

  @Test func sliderRangeAndValueText() {
    var m = AccessibilityModel()
    m.set(.role, value: "slider")
    m.set(.valueMin, value: "0")
    m.set(.valueMax, value: "200")
    m.set(.valueNow, value: "50")
    let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(r.traits == [.adjustable])
    #expect(r.value == "25%")

    m.set(.valueText, value: "Quarter volume")
    let r2 = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(r2.value == "Quarter volume")

    var noBounds = AccessibilityModel()
    noBounds.set(.role, value: "progressbar")
    noBounds.set(.valueNow, value: "42")
    #expect(noBounds.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false).value == "42")
  }

  @Test func ariaHiddenAndInertOverrideRole() {
    var hidden = AccessibilityModel()
    hidden.set(.role, value: "button")
    hidden.set(.label, value: "Save")
    hidden.set(.hidden, value: "true")
    let rh = hidden.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(rh.isElement == false)
    #expect(rh.elementsHidden == true)
    #expect(rh.blockInteraction == false)
    #expect(rh.traits == [])

    var inert = AccessibilityModel()
    inert.set(.role, value: "button")
    inert.set(.inert, value: "true")
    let ri = inert.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(ri.isElement == false)
    #expect(ri.elementsHidden == true)
    #expect(ri.blockInteraction == true)
  }

  @Test func cssVisibilityHiddenHidesSelfWithoutHidingChildren() {
    var m = AccessibilityModel()
    m.set(.role, value: "button")
    m.cssHidden = true
    let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
    #expect(r.isElement == false)
    #expect(r.elementsHidden == false)
    #expect(r.traits == [])
  }

  @Test func liveRegionsAndImplicitAlertStatus() {
    var alert = AccessibilityModel()
    alert.set(.role, value: "alert")
    #expect(alert.resolve(kind: .text, defaults: textDefaults, hasAccessibleChild: false).live == .assertive)

    var status = AccessibilityModel()
    status.set(.role, value: "status")
    #expect(status.resolve(kind: .text, defaults: textDefaults, hasAccessibleChild: false).live == .polite)

    // Explicit aria-live="off" overrides implicit role live mode.
    alert.set(.live, value: "off")
    #expect(alert.resolve(kind: .text, defaults: textDefaults, hasAccessibleChild: false).live == .off)
  }

  @Test func labelWithoutRoleFollowsViewKindRules() {
    var m = AccessibilityModel()
    m.set(.label, value: "Avatar")

    let img = m.resolve(kind: .image, defaults: imageDefaults, hasAccessibleChild: false)
    #expect(img.isElement == true)
    #expect(img.traits.contains(.image))
    #expect(img.label == "Avatar")

    let leafBox = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(leafBox.isElement == true)
    #expect(leafBox.label == "Avatar")

    let parentBox = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: true)
    #expect(parentBox.isElement == false)
    #expect(parentBox.containerType == .semanticGroup)
    #expect(parentBox.label == "Avatar")

    let scroll = m.resolve(kind: .scroll, defaults: containerDefaults, hasAccessibleChild: true)
    #expect(scroll.isElement == false)
    #expect(scroll.containerType == .semanticGroup)

    // Input with only aria-label leaves traits, value, and hint untouched (preserving native traits & dynamic value).
    let inputWithLabel = m.resolve(kind: .input, defaults: inputDefaults, hasAccessibleChild: false)
    #expect(inputWithLabel.label == "Avatar")
    #expect(inputWithLabel.value == nil)
    #expect(inputWithLabel.hint == nil)
    #expect(inputWithLabel.overridesTraits == false)
    #expect(inputWithLabel.overridesIsElement == false)

    // Without aria-label, label resolves to nil (so UILabel/UITextField/MultilineTextInputView restore native behavior).
    var reqOnly = AccessibilityModel()
    reqOnly.set(.required, value: "true")
    let inputDefault = reqOnly.resolve(kind: .input, defaults: inputDefaults, hasAccessibleChild: false)
    #expect(inputDefault.label == nil)
    #expect(inputDefault.value == nil)
    #expect(inputDefault.hint == "required")
    #expect(inputDefault.overridesTraits == false)

    // Text with aria-label and role="heading" -> clearing aria-label returns label == nil so UILabel reads live text.
    var headingText = AccessibilityModel()
    headingText.set(.role, value: "heading")
    headingText.set(.label, value: "Custom")
    #expect(headingText.resolve(kind: .text, defaults: textDefaults, hasAccessibleChild: false).label == "Custom")
    headingText.set(.label, value: nil)
    let afterClear = headingText.resolve(kind: .text, defaults: textDefaults, hasAccessibleChild: false)
    #expect(afterClear.label == nil)
    #expect(afterClear.traits == [.header])
  }

  @Test func hintsModalExpandedCurrentBusyAndFullReset() {
    var m = AccessibilityModel()
    m.set(.role, value: "button")
    m.set(.expanded, value: "true")
    m.set(.busy, value: "true")
    m.set(.current, value: "page")
    m.set(.roleDescription, value: "accordion")
    m.set(.description, value: "Opens details")
    m.set(.modal, value: "true")
    let r = m.resolve(kind: .container, defaults: containerDefaults, hasAccessibleChild: false)
    #expect(r.traits.contains(.selected))
    #expect(r.traits.contains(.updatesFrequently))
    #expect(r.value == "expanded, busy")
    #expect(r.hint == "accordion, Opens details")
    #expect(r.viewIsModal == true)
    #expect(m.isEmpty == false)

    // Clearing every field returns isEmpty == true.
    for key in [A11yKey.role, .expanded, .busy, .current, .roleDescription, .description, .modal] {
      m.set(key, value: nil)
    }
    #expect(m.isEmpty == true)
  }
}
#endif
