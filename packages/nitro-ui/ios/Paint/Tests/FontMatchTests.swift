// The font matcher against the cases of packages/nitro-ui/test/vectors/font-match.txt (the Kotlin matcher
// runs the same file), and the faces' JSON and table. Runs on macOS (scripts/paint-tests-macos.sh).

#if CSS_PAINT_TESTS
import Foundation
import Testing
@testable import NitroCss

private typealias P = CssPaint

private func vectors() throws -> String {
    // ios/Paint/Tests → the package (three up), then test/vectors.
    let package = URL(fileURLWithPath: #filePath).resolvingSymlinksInPath()
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    return try String(contentsOf: package.appendingPathComponent("test/vectors/font-match.txt"), encoding: .utf8)
}

private func style(_ word: Substring) -> P.FontFace.Style {
    if word == "italic" { return .italic }
    if word.hasPrefix("oblique") {
        let parts = word.split(separator: ":").dropFirst().compactMap { Float($0) }
        return .oblique(parts.first ?? 14, parts.last ?? 14)
    }
    return .normal
}

@Test func theMatcherPicksTheFacesOfTheVectors() throws {
    var faces: [P.FontFace] = []
    var name = ""
    var checked = 0
    for line in try vectors().split(separator: "\n") {
        let words = line.split(separator: " ")
        switch words.first {
        case "case":
            name = words.dropFirst().joined(separator: " ")
            faces = []
        case "face":
            faces.append(P.FontFace(
                family: "F", weight: Float(words[1])!...Float(words[2])!, style: style(words[3]),
                stretch: Float(words[4])!...Float(words[5])!, features: [], variations: [], sources: [.asset("a")]))
        case "want":
            let request = P.FontRequest(weight: Float(words[1])!, italic: words[2] == "italic", stretch: Float(words[3])!)
            var expected = P.FontChoice(index: Int(words[5])!, weightAxis: nil, widthAxis: nil, syntheticBold: false, syntheticItalic: false)
            for flag in words.dropFirst(6) {
                if flag == "bold" { expected.syntheticBold = true }
                if flag == "slant" { expected.syntheticItalic = true }
                if flag.hasPrefix("wght=") { expected.weightAxis = Float(flag.dropFirst(5)) }
                if flag.hasPrefix("wdth=") { expected.widthAxis = Float(flag.dropFirst(5)) }
            }
            #expect(P.FontMatcher.pick(faces, request) == expected, "\(name): \(line)")
            checked += 1
        default: break
        }
    }
    #expect(checked > 60)
    #expect(P.FontMatcher.pick([], P.FontRequest(weight: 400, italic: false)) == nil)
}

@Test func facesAreReadFromJsonAndKeptByFile() {
    let json = """
    [{"family":"Brand","weight":[100,900],"style":"oblique","oblique":[10,20],"stretch":[75,125],
      "features":[["ss01",1]],"variations":[["opsz",14]],"src":[{"local":"Brand Bold"},{"asset":"nitro_font_ab"}]},
     {"family":"Icons","weight":[400,400],"style":"italic","oblique":[0,0],"stretch":[100,100],"features":[],"variations":[],"src":[{"asset":"x"}]},
     {"family":"NoSource","weight":[400,400],"style":"normal","oblique":[0,0],"stretch":[100,100],"features":[],"variations":[],"src":[]}]
    """
    let faces = P.FontFace.parse(json: json)
    #expect(faces.count == 2)
    #expect(faces[0] == P.FontFace(family: "Brand", weight: 100...900, style: .oblique(10, 20), stretch: 75...125,
                                   features: [("ss01", 1)], variations: [("opsz", 14)],
                                   sources: [.local("Brand Bold"), .asset("nitro_font_ab")]))
    #expect(faces[1].style == .italic)
    #expect(P.FontFace.parse(json: "not json").isEmpty)

    var table = P.FontFaceTable()
    #expect(table.isEmpty)
    let set1 = table.set(file: "a.css", faces: [])
    #expect(!set1)
    let set2 = table.set(file: "a.css", faces: [faces[0]])
    #expect(set2)
    let set3 = table.set(file: "b.css", faces: [faces[1], faces[0]])
    #expect(set3)
    // The same faces again change nothing.
    let set4 = table.set(file: "a.css", faces: [faces[0]])
    #expect(!set4)
    // A family's faces in the files' order, whatever the case of its name.
    #expect(table.faces(of: "brand").count == 2)
    #expect(table.faces(of: "ICONS") == [faces[1]])
    #expect(table.faces(of: "Other").isEmpty)
    // A file registered again replaces its own faces and keeps its place; one with no faces left has none.
    let set5 = table.set(file: "a.css", faces: [faces[1]])
    #expect(set5)
    #expect(table.faces(of: "Icons").count == 2)
    #expect(table.files.map(\.file) == ["a.css", "b.css"])
    let set6 = table.set(file: "b.css", faces: [])
    #expect(set6)
    #expect(table.faces(of: "Brand").isEmpty)
}
#endif
