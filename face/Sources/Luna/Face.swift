// How it looks. Four sizes of type and no boxes: content is typeset straight onto the dusk,
// headline and messages in a serif. Gloss is kept for the few things you press.
// Amber means "Luna needs you" and nothing else.

import SwiftUI

extension Color {
    static let ink = Color(red: 0.95, green: 0.965, blue: 1)
    static let quiet = Color(red: 0.91, green: 0.94, blue: 1).opacity(0.72)
    static let faint = Color(red: 0.91, green: 0.94, blue: 1).opacity(0.56)
    static let moon = Color(red: 0.72, green: 0.82, blue: 1)
    static let amber = Color(red: 1, green: 0.74, blue: 0.42)
}
extension Font {
    static let headline34 = Font.system(size: 34, weight: .regular, design: .serif)
    static let voice22 = Font.system(size: 22, weight: .regular)
    static let letter = Font.system(size: 19, weight: .regular, design: .serif)
    static let row = Font.system(size: 17, weight: .regular)
    static let small = Font.system(size: 13, weight: .medium)
}
extension Animation {
    /// How anything on the Stage moves. With Reduce Motion it gets there without the spring.
    static var settle: Animation { calm ?? .spring(response: 0.42, dampingFraction: 0.86) }
    /// How a pressed thing answers: with a little bounce.
    static var bounce: Animation { calm ?? .spring(response: 0.28, dampingFraction: 0.55) }
    private static var calm: Animation? { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion ? .easeOut(duration: 0.18) : nil }
}

/// Arrives lit and a little out of focus, then settles. With Reduce Motion it only fades in.
struct Arrive: ViewModifier {
    let on: Bool
    @Environment(\.accessibilityReduceMotion) private var calm
    func body(content: Content) -> some View {
        let away = !on && !calm
        content.opacity(on ? 1 : 0).blur(radius: away ? 7 : 0).brightness(away ? 0.5 : 0).offset(y: away ? 10 : 0)
    }
}
extension AnyTransition {
    static let arrive = AnyTransition.asymmetric(insertion: .modifier(active: Arrive(on: false), identity: Arrive(on: true)), removal: .opacity)
}

struct Face: View {
    @Bindable var luna: Luna
    @FocusState private var typing: Bool
    private static let foot: CGFloat = 46

    /// How much of the screen words may take. The dusk is solid just past this (see Light).
    private static let most: CGFloat = 0.57

    var body: some View {
        GeometryReader { screen in
            UpTo(height: screen.size.height * Self.most - Self.foot) {
                VStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 22) {
                        if luna.showsDay { DayView(luna: luna).transition(.arrive) }
                        if let glance = luna.glance, !luna.glanceInRow { GlanceLine(glance: glance, soft: luna.soft, alone: !luna.showsDay && !luna.showsSheet).transition(.arrive) }
                        if luna.showsSheet { Sheet(luna: luna).transition(.arrive) }
                    }
                    .frame(maxWidth: 680, alignment: .leading)
                    spoken.frame(minHeight: 30).padding(.top, 26)
                }
                .frame(maxWidth: .infinity)
            }
            .onGeometryChange(for: CGFloat.self, of: \.size.height) { luna.height = $0 + Self.foot }
            .padding(.horizontal, 40)
            .padding(.bottom, Self.foot)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
        }
        .overlay(alignment: .bottomLeading) { Moments(moments: luna.moments).opacity(luna.recalling ? 1 : 0).animation(.easeOut(duration: 0.4), value: luna.recalling) }
        .foregroundStyle(Color.ink)
        .opacity(luna.awake ? 1 : 0)
        .animation(.settle, value: luna.glance)
        .animation(.settle, value: luna.rows)
        .animation(.settle, value: luna.hold)
        .animation(.settle, value: luna.draft)
        .animation(.settle, value: luna.page)
        .animation(.settle, value: luna.showsDay)
        .animation(.settle, value: luna.say ?? luna.trouble)
        .animation(.easeOut(duration: 0.3), value: luna.awake)
        .environment(\.colorScheme, .dark)
        .allowsWindowActivationEvents(true) // Luna is never the front app: the first click must count
    }

    /// One place for words: yours as you say them, then Luna's reply, then anything gone wrong.
    @ViewBuilder private var spoken: some View {
        if luna.typing != nil {
            TextField("", text: Binding(get: { luna.typing ?? "" }, set: { luna.typing = $0 }), prompt: Text("I’m listening. Talk, or type.").foregroundStyle(Color.faint))
                .textFieldStyle(.plain).font(.voice22).multilineTextAlignment(.center).tint(.white)
                .focused($typing).onAppear { typing = true }
                .onSubmit { luna.submit() }
                .onExitCommand { luna.putAway() }
                .accessibilityLabel("Type to Luna")
        } else if let reply = luna.trouble ?? luna.say {
            Text(reply).font(.row).lineSpacing(3).lineLimit(3).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true).frame(maxWidth: 680).id(reply).transition(.arrive)
        } else if !luna.words.isEmpty {
            Text(struck(luna.words)).font(.voice22).lineLimit(1).truncationMode(.head)
                .foregroundStyle(luna.settled ? Color.faint : Color.ink)
                .shadow(color: .white.opacity(luna.settled ? 0 : 0.35), radius: 14)
                .contentTransition(.interpolate)
        } else if luna.state == .listening {
            Text("Listening").font(.voice22).foregroundStyle(Color.faint)
        }
    }

    /// A day you took back ("Thursday, no, Friday") is struck through as you correct it.
    private func struck(_ text: String) -> AttributedString {
        var out = AttributedString(text)
        let days = "monday|tuesday|wednesday|thursday|friday|saturday|sunday|today|tomorrow"
        guard let regex = try? Regex("(?i)\\b(\(days))\\b(?=.*\\b(no|wait|actually|sorry|mean)\\b.*\\b(\(days))\\b)") else { return out }
        for match in text.matches(of: regex) {
            let from = text.distance(from: text.startIndex, to: match.range.lowerBound), length = text[match.range].count
            let start = out.index(out.startIndex, offsetByCharacters: from)
            let range = start..<out.index(start, offsetByCharacters: length)
            out[range].strikethroughStyle = .single
            out[range].foregroundColor = Color.faint
        }
        return out
    }
}

/// The top of the Stage: a quiet line, then what matters in the serif.
struct Headline: View {
    let small: String
    let text: Text
    /// Keep room for two lines, so that what is below does not move while this is written.
    var roomy = false
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !small.isEmpty { Text(small).font(.small).foregroundStyle(Color.quiet) }
            text.font(.headline34).lineSpacing(1).lineLimit(2, reservesSpace: roomy).fixedSize(horizontal: false, vertical: true)
                .contentTransition(.opacity).accessibilityAddTraits(.isHeader)
        }
    }
}

struct DayView: View {
    let luna: Luna
    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            let rest = Text(luna.lede?.text("rest") ?? "").foregroundStyle(Color.quiet)
            if luna.about == nil { Headline(small: luna.day?.text("title") ?? "", text: Text("\(luna.lede?.text("lead") ?? "") \(rest)"), roomy: true).transition(.opacity) }
            Reading(luna: luna) {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(luna.about.map { [$0] } ?? luna.rows) { row in
                        RowView(row: row, luna: luna).transition(.arrive)
                    }
                }
            }
            .fixedSize(horizontal: false, vertical: luna.about != nil) // one row never scrolls, and leaves its room to the letter
        }
    }
}

/// Anything you can point at or press. It catches the light under the pointer, and when
/// Luna thinks it is what you mean.
struct Touchable<Content: View>: View {
    let row: Row
    let luna: Luna
    @ViewBuilder let content: (Bool) -> Content
    @State private var hover = false

    private var press: (() -> Void)? {
        if row.kind == "task" { return { luna.tick(row) } }
        let tap = row.text("tap")
        return tap.isEmpty ? nil : { luna.touch(tap) }
    }
    /// Plain words are only read; a row can always be pointed at ("move this").
    private var answers: Bool { press != nil || !["prose", "note"].contains(row.kind) }

    var body: some View {
        Group {
            if let press {
                Button(action: press) { content(hover).contentShape(Rectangle()) }.buttonStyle(Touch())
            } else {
                content(hover).contentShape(Rectangle()).accessibilityElement(children: .combine)
            }
        }
        .background(alignment: .leading) {
            RadialGradient(colors: [.white.opacity(luna.marked == row.id ? 0.17 : !hover ? 0 : press == nil ? 0.08 : 0.13), .clear], center: .leading, startRadius: 0, endRadius: 420)
                .padding(.horizontal, -18).clipShape(RoundedRectangle(cornerRadius: 9))
        }
        .onHover { inside in
            guard answers else { return }
            hover = inside
            if inside { luna.pointing = row.id } else if luna.pointing == row.id { luna.pointing = nil }
        }
        .animation(.settle, value: hover)
    }
}

/// Gives a little under the finger.
struct Touch: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? 0.6 : 1).animation(.easeOut(duration: 0.12), value: configuration.isPressed)
    }
}

/// One line: a row of the day, or an item of a page.
struct RowView: View {
    let row: Row
    let luna: Luna

    private var done: Bool { row.flag("done") }
    private var waiting: Bool { ["leaving", "asking"].contains(row.text("state")) }
    private var urgent: Bool { row.kind == "task" && !done }
    private var moving: Glance? { luna.glanceInRow && luna.marked == row.id ? luna.glance : nil }

    var body: some View {
        Touchable(row: row, luna: luna) { hover in
            HStack(alignment: .firstTextBaseline, spacing: 16) {
                lead(hover).frame(width: 46, alignment: .leading)
                Text(row.text("title")).font(.row).strikethrough(done, color: .faint).lineLimit(1)
                    .foregroundStyle(done ? Color.faint : row.text("state") == "leaving" ? Color.quiet : Color.ink)
                Spacer(minLength: 12)
                if let to = moving?.to {
                    // where it is going, shown in place while you are still saying it
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Image(systemName: "arrow.right").font(.system(size: 13, weight: .light)).foregroundStyle(Color.faint)
                        Text(to).font(.row).contentTransition(.numericText()).foregroundStyle(luna.soft ? Color.quiet : Color.ink)
                        if !luna.soft, let note = moving?.note { Text(note).font(.small).foregroundStyle(Color.quiet) }
                    }
                    .lineLimit(1).transition(.arrive)
                } else {
                    Text(row.text("meta")).font(.small).foregroundStyle(urgent ? Color.ink : waiting ? Color.quiet : Color.faint).lineLimit(1)
                }
            }
            .padding(.vertical, 6.5)
        }
        .accessibilityValue(row.kind == "task" ? (done ? "Done" : "Not done") : "")
    }

    @ViewBuilder private func lead(_ hover: Bool) -> some View {
        switch row.kind {
        case "task": Bead(filled: done, hover: hover).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 2.5 }
        case "mail": quiet("Reply")
        case "item": quiet(row.text("lead"))
        default: quiet(row.text("time"))
        }
    }
    private func quiet(_ word: String) -> some View {
        Text(word).font(.small.monospacedDigit()).foregroundStyle(waiting ? Color.faint : Color.quiet).lineLimit(1)
    }
}

/// The one material you press: a bead of light.
struct Bead: View {
    let filled: Bool
    let hover: Bool
    var body: some View {
        Circle()
            .fill(filled ? AnyShapeStyle(RadialGradient(colors: [.white, .moon], center: .init(x: 0.35, y: 0.28), startRadius: 0, endRadius: 12)) : AnyShapeStyle(Color.white.opacity(hover ? 0.18 : 0.001)))
            .strokeBorder(filled ? Color.clear : hover ? .white : Color.quiet, lineWidth: 1.25)
            .shadow(color: .white.opacity(filled ? 0.7 : hover ? 0.5 : 0), radius: filled ? 8 : 5)
            .frame(width: 15, height: 15)
            .scaleEffect(hover ? 1.18 : 1)
            .animation(.bounce, value: filled)
    }
}

struct GlanceLine: View {
    let glance: Glance
    let soft: Bool
    /// With nothing else on the Stage it sits in the middle; otherwise it lines up with the rest.
    let alone: Bool
    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(glance.title)
                if let to = glance.to {
                    Text(glance.from).foregroundStyle(Color.faint).strikethrough(!soft, color: .faint)
                    Image(systemName: "arrow.right").font(.system(size: 17, weight: .light)).foregroundStyle(Color.faint)
                    Text(to).contentTransition(.numericText()).opacity(soft ? 0.75 : 1)
                } else {
                    Text(glance.from).foregroundStyle(Color.quiet)
                }
            }
            .font(.voice22)
            if let note = glance.note { Text(note).font(.small).foregroundStyle(Color.quiet) }
        }
        .frame(maxWidth: .infinity, alignment: glance.to == nil && alone ? .center : .leading)
    }
}

/// What a waiting message is, and who it is for.
struct HoldHead: View {
    let hold: Hold
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(hold.title).font(.headline34).foregroundStyle(Color.amber).lineLimit(2).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
            Text(hold.fields.compactMap(\.last).joined(separator: "  ·  ")).font(.small).foregroundStyle(Color.quiet).lineLimit(1)
        }
    }
}

/// The yes and the no. They sit on the line of light, not in a dialog.
struct HoldFoot: View {
    let hold: Hold
    let luna: Luna
    var body: some View {
        HStack(spacing: 20) {
            Button(hold.yes) { luna.answer(true) }.buttonStyle(Drop(needsYou: true))
            Button(hold.no) { luna.answer(false) }.buttonStyle(Word())
            Spacer()
            Text(hold.practice ? "Practice only: this will not leave your Mac" : "Say “send it”, or say what to change").font(.small).foregroundStyle(Color.faint)
        }
    }
}

/// A plain word you can press; it brightens under the pointer.
struct Word: ButtonStyle {
    @State private var hover = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(.row).foregroundStyle(hover ? Color.ink : Color.quiet).opacity(configuration.isPressed ? 0.6 : 1)
            .padding(.vertical, 9).contentShape(Rectangle())
            .onHover { hover = $0 }.animation(.settle, value: hover)
    }
}

/// A glossy drop of light. Amber is the only one that sends; the clear one is for small things.
struct Drop: ButtonStyle {
    let needsYou: Bool
    @State private var hover = false
    func makeBody(configuration: Configuration) -> some View {
        let glow = needsYou ? Color.amber : .moon
        configuration.label
            .font(needsYou ? .system(size: 17, weight: .semibold) : .small).foregroundStyle(needsYou ? Color(red: 0.23, green: 0.12, blue: 0) : .ink)
            .padding(.horizontal, needsYou ? 24 : 16).padding(.vertical, needsYou ? 9 : 7)
            .background {
                Capsule().fill(LinearGradient(colors: needsYou ? [Color(red: 1, green: 0.86, blue: 0.62), .amber, Color(red: 0.96, green: 0.6, blue: 0.24)] : [.moon.opacity(0.3), .moon.opacity(0.14), .moon.opacity(0.3)], startPoint: .top, endPoint: .bottom))
                    .overlay(alignment: .top) { Capsule().fill(LinearGradient(colors: [.white.opacity(needsYou ? 0.85 : 0.42), .white.opacity(0)], startPoint: .top, endPoint: .bottom)).frame(height: needsYou ? 14 : 11).padding(.horizontal, 7).padding(.top, 1.5) }
                    .shadow(color: glow.opacity((hover ? 0.75 : 0.4) * (needsYou ? 1 : 0.35)), radius: hover ? 22 : 13)
            }
            .scaleEffect(configuration.isPressed ? 0.95 : hover ? 1.04 : 1)
            .onHover { hover = $0 }
            .animation(.bounce, value: hover)
            .animation(.bounce, value: configuration.isPressed)
    }
}

/// Time: what Luna changed, as beads on the line itself.
struct Moments: View {
    let moments: [Moment]
    var body: some View {
        HStack(alignment: .bottom, spacing: 18) {
            ForEach(Array(moments.suffix(3).enumerated()), id: \.offset) { _, moment in
                VStack(alignment: .leading, spacing: 6) {
                    Text(moment.label).font(.small).foregroundStyle(moment.on ? Color.quiet : Color.faint).strikethrough(!moment.on).lineLimit(1).frame(maxWidth: 190, alignment: .leading)
                    RoundedRectangle(cornerRadius: moment.locked ? 1.5 : 4)
                        .fill(moment.on ? Color.white : .clear).strokeBorder(.white.opacity(0.7), lineWidth: 1)
                        .frame(width: 8, height: 8).rotationEffect(.degrees(moment.locked ? 45 : 0)).shadow(color: .white.opacity(moment.on ? 0.7 : 0), radius: 5)
                }
                .accessibilityElement(children: .combine).accessibilityValue(moment.on ? "" : "Undone")
                .transition(.arrive)
            }
        }
        .fixedSize().padding(.leading, 28).padding(.bottom, 16)
        .animation(.settle, value: moments)
    }
}
