internal import NitroModules
internal import NitroUIRenderer
internal import UIKit

/// What holds a part of a text's content: the text itself (`HybridCssRichText`) or a run (`HybridCssTextRun`).
///
/// A holder's `content` is the strings around its element children: `n + 1` strings for `n` child positions. A run
/// child fills the position its `slot` names: it goes between the strings `slot` and `slot + 1`, after the runs of
/// the same position that come before it among the children (a component that renders several texts).
protocol TextContentHolder: AnyObject {
  var content: [String] { get }
  /// Its run children in order. Weak: a run is kept by its host instance in JS, and it keeps its parent
  /// (`parentReference`), as every view does.
  var runs: [WeakRun] { get set }
  /// Its content, a child's, or its children changed.
  func contentChanged()
}

struct WeakRun {
  weak var run: HybridCssTextRun?
}

extension TextContentHolder {
  /// Puts a run among the children, before `before` (at the end without it). Anything but a run is refused: a text
  /// draws characters only.
  func adopt(_ child: any HybridViewSpec, before: (any HybridViewSpec)?, parent: any HybridViewSpec) throws {
    guard let run = child as? HybridCssTextRun else {
      throw RuntimeError(
        "A Text takes only text and nested Text as children: \(type(of: child)) is neither. Put a view beside the Text, not inside it.")
    }
    runs.removeAll { $0.run == nil || $0.run === run }
    if let before = before as? HybridCssTextRun, let at = runs.firstIndex(where: { $0.run === before }) {
      runs.insert(WeakRun(run: run), at: at)
    } else {
      runs.append(WeakRun(run: run))
    }
    run.parentReference = parent
    contentChanged()
  }

  func release(_ child: any HybridViewSpec) {
    runs.removeAll { $0.run == nil || $0.run === (child as AnyObject) }
    child.parentReference = nil
    contentChanged()
  }
}

/// A piece of an assembled string that is inside a run: UTF-16 units, and the innermost run.
struct TextPiece {
  var start: Int
  var end: Int
  var run: HybridCssTextRun
}

enum TextAssembly {
  /// A text's whole string from its content and its runs', and the pieces of it that are inside a run.
  static func assemble(_ text: any TextContentHolder) -> (string: String, pieces: [TextPiece]) {
    let out = NSMutableString()
    var pieces: [TextPiece] = []
    func walk(_ holder: any TextContentHolder, in run: HybridCssTextRun?) {
      let content = holder.content
      let children = holder.runs.compactMap(\.run)
      for (position, string) in content.enumerated() {
        if !string.isEmpty {
          let start = out.length
          out.append(string)
          if let run { pieces.append(TextPiece(start: start, end: out.length, run: run)) }
        }
        for child in children where child.position == position { walk(child, in: child) }
      }
      // A run whose position its parent's content doesn't have (yet): after everything.
      for child in children where child.position >= content.count { walk(child, in: child) }
    }
    walk(text, in: nil)
    return (out as String, pieces)
  }
}
