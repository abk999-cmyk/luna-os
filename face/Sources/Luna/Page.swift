// What is set to be read: a page, a piece while it is being written, or a message waiting for
// a yes. They are one sheet, with one place for the words and the same room kept under them,
// so the words do not move when one becomes the next.

import SwiftUI

struct Sheet: View {
    let luna: Luna
    /// How tall the page was before its words began to change. It keeps that room meanwhile.
    @State private var kept: CGFloat = 0
    static let foot: CGFloat = 40

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if let hold = luna.hold {
                HoldHead(hold: hold).transition(.arrive)
            } else if let page = luna.page, luna.draft == nil || luna.rewriting {
                // the old title steps back until the page says what the new words are
                Headline(small: page.text("meta"), text: Text(page.text("title"))).opacity(luna.rewriting ? 0.4 : 1).transition(.arrive)
            }
            Reading(name: "sheet", luna: luna) {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(luna.blocks, id: \.place) { block in
                        BlockView(block: block, luna: luna).padding(.top, luna.gap(above: block)).transition(.arrive)
                    }
                }
                .onGeometryChange(for: CGFloat.self, of: \.size.height) { if !luna.rewriting { kept = $0 } }
                .frame(minHeight: luna.rewriting ? kept : 0, alignment: .top)
            }
            if luna.hasFoot { foot.frame(height: Self.foot) }
        }
    }

    @ViewBuilder private var foot: some View {
        if let hold = luna.hold {
            HoldFoot(hold: hold, luna: luna).transition(.arrive)
        } else if luna.draft != nil {
            Color.clear
        } else {
            HStack(spacing: 20) {
                if !luna.copyable.isEmpty {
                    CopyButton(text: luna.copyable)
                    Spacer(minLength: 0)
                }
                if let note = luna.closing { BlockView(block: note, luna: luna) }
            }
            .transition(.arrive)
        }
    }
}

extension Luna {
    var showsSheet: Bool { hold != nil || draft != nil || page != nil }
    /// The words of the page on show are being replaced.
    var rewriting: Bool { draft != nil && hold == nil && page != nil && rows.contains { $0.kind == "prose" } }

    /// The waiting message, else the words as they are written, else the page. The first
    /// prose has the same place in all three.
    var blocks: [Row] {
        if let words = hold?.body.joined(separator: "\n\n") ?? draft { return [Row(id: "", kind: "prose", props: ["text": .text(words)], instead: "words")] }
        var blocks = page == nil ? [] : rows
        if closing != nil { blocks.removeLast() }
        if let first = blocks.firstIndex(where: { $0.kind == "prose" }) { blocks[first].instead = "words" }
        return blocks
    }
    /// A note that ends the page sits at its foot, beside the button.
    var closing: Row? { rows.last?.kind == "note" ? rows.last : nil }
    var copyable: String { rows.filter { $0.kind == "prose" && $0.flag("copy") }.map { $0.text("text") }.joined(separator: "\n\n") }
    var hasFoot: Bool { hold != nil || draft != nil || closing != nil || !copyable.isEmpty }

    /// Items follow each other closely, like the day's rows; everything else gets room.
    func gap(above block: Row) -> CGFloat {
        guard let i = blocks.firstIndex(where: { $0.place == block.place }), i > 0 else { return 0 }
        return block.kind == "item" && blocks[i - 1].kind == "item" ? 0 : 14
    }

    func touch(_ tap: String) {
        guard var command = try? JSONSerialization.jsonObject(with: Data(tap.utf8)) as? [String: Any] else { return }
        command["c"] = "touch"
        send(command)
    }
}

struct BlockView: View {
    let block: Row
    let luna: Luna
    var body: some View {
        switch block.kind {
        case "prose": Touchable(row: block, luna: luna) { _ in Prose(text: block.text("text"), forming: luna.draft != nil && luna.hold == nil).opacity(luna.draft != nil && luna.hold != nil ? 0.5 : 1) }
        case "note": Touchable(row: block, luna: luna) { hover in Text(block.text("text")).font(.small).foregroundStyle(hover ? Color.ink : Color.quiet).lineLimit(2) }
        default: RowView(row: block, luna: luna)
        }
    }
}

/// Words set to be read: a serif, about seventy letters to a line.
struct Prose: View {
    let text: String
    /// Still being written: the newest letters are only just coming out of the dusk.
    var forming = false

    var body: some View {
        let paragraphs = text.components(separatedBy: "\n\n").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        VStack(alignment: .leading, spacing: 14) {
            ForEach(Array(paragraphs.enumerated()), id: \.offset) { i, paragraph in
                Text(forming && i == paragraphs.count - 1 ? fading(paragraph) : AttributedString(paragraph))
                    .font(.letter).lineSpacing(4.5).fixedSize(horizontal: false, vertical: true)
                    .contentTransition(forming ? .identity : .interpolate)
            }
        }
        .frame(maxWidth: 600, alignment: .leading)
    }

    private func fading(_ paragraph: String) -> AttributedString {
        var out = AttributedString(paragraph)
        let tail = 24
        for (i, at) in out.characters.indices.suffix(tail).enumerated() {
            let left = 1 - Double(i + 1 + max(0, tail - paragraph.count)) / Double(tail + 2)
            out[at..<out.characters.index(after: at)].foregroundColor = Color.ink.opacity(left)
        }
        return out
    }
}

/// One quiet press that says for a moment that it worked.
struct CopyButton: View {
    let text: String
    @State private var copied = false
    var body: some View {
        Button {
            NSPasteboard.general.clearContents()
            copied = NSPasteboard.general.setString(text, forType: .string)
        } label: {
            // both words are always there, so the button keeps its size
            ZStack {
                Text("Copy").opacity(copied ? 0 : 1)
                Label("Copied", systemImage: "checkmark").opacity(copied ? 1 : 0)
            }
            .animation(.settle, value: copied)
        }
        .buttonStyle(Drop(needsYou: false))
        .task(id: copied) {
            guard copied else { return }
            AccessibilityNotification.Announcement("Copied").post()
            try? await Task.sleep(for: .seconds(1.6))
            copied = false
        }
        .accessibilityLabel("Copy the text")
    }
}

/// As tall as its content until there is no more room; then it scrolls, and fades where there
/// is more to see.
struct Reading<Content: View>: View {
    let name: String
    let luna: Luna
    @ViewBuilder let content: Content
    @State private var more = More()
    @State private var position = ScrollPosition(edge: .top)

    struct More: Equatable { var above = false, below = false }

    var body: some View {
        ScrollView { content.frame(maxWidth: .infinity, alignment: .leading) }
            .scrollPosition($position)
            .scrollIndicators(.never)
            .scrollBounceBehavior(.basedOnSize)
            .scrollClipDisabled() // the light behind a row reaches a little past the column
            .onScrollGeometryChange(for: More.self) { More(above: $0.contentOffset.y > 2, below: $0.contentSize.height - $0.containerSize.height - $0.contentOffset.y > 2) } action: { more = $1 }
            .mask {
                VStack(spacing: 0) {
                    LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom).frame(height: more.above ? 40 : 0)
                    Color.black
                    LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom).frame(height: more.below ? 56 : 0)
                }
                .padding(.horizontal, -24).animation(.easeOut(duration: 0.2), value: more)
            }
            .onChange(of: more) { luna.long = more == More() ? (luna.long == name ? nil : luna.long) : name }
            .onChange(of: luna.page?.text("title")) { position.scrollTo(edge: .top) }
            .onDisappear { if luna.long == name { luna.long = nil } }
    }
}

/// Lets its content be as tall as it likes, up to a limit.
struct UpTo: Layout {
    let height: CGFloat
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let size = subviews[0].sizeThatFits(.init(width: proposal.width, height: nil))
        return CGSize(width: size.width, height: min(size.height, height))
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews[0].place(at: bounds.origin, proposal: .init(bounds.size))
    }
}
