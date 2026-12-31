// How it looks. Four sizes of type and no boxes: content is typeset straight onto the dusk,
// headline and messages in a serif. Gloss is kept for the few things you press.
// Amber means "Luna needs you" and nothing else.

import SwiftUI

extension Color {
    static let ink = Color(red: 0.95, green: 0.965, blue: 1)
    static let quiet = Color(red: 0.91, green: 0.94, blue: 1).opacity(0.72)
    static let faint = Color(red: 0.91, green: 0.94, blue: 1).opacity(0.56)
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
    static let settle = Animation.spring(response: 0.42, dampingFraction: 0.86)
}

/// Arrives lit and a little out of focus, then settles.
struct Arrive: ViewModifier {
    let on: Bool
    func body(content: Content) -> some View {
        content.opacity(on ? 1 : 0).blur(radius: on ? 0 : 7).brightness(on ? 0 : 0.5).offset(y: on ? 0 : 10)
    }
}
extension AnyTransition {
    static let arrive = AnyTransition.asymmetric(insertion: .modifier(active: Arrive(on: false), identity: Arrive(on: true)), removal: .opacity)
}

struct Face: View {
    @Bindable var luna: Luna
    @FocusState private var typing: Bool
    private static let foot: CGFloat = 46

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            VStack(alignment: .leading, spacing: 22) {
                if luna.showsDay { DayView(luna: luna).transition(.arrive) }
                if let glance = luna.glance, !luna.glanceInRow { GlanceLine(glance: glance, soft: luna.soft).transition(.arrive) }
                if let hold = luna.hold { Held(hold: hold, luna: luna).transition(.arrive) } else if let draft = luna.draft { Draft(text: draft).transition(.arrive) }
            }
            .frame(maxWidth: 680, alignment: .leading)
            .onGeometryChange(for: CGFloat.self, of: \.size.height) { luna.height = $0 + 56 + Self.foot }
            spoken.frame(height: 30).padding(.top, 26)
        }
        .padding(.horizontal, 40)
        .padding(.bottom, Self.foot)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .overlay(alignment: .bottomLeading) { Moments(moments: luna.moments) }
        .foregroundStyle(Color.ink)
        .opacity(luna.awake ? 1 : 0)
        .animation(.settle, value: luna.glance)
        .animation(.settle, value: luna.rows)
        .animation(.settle, value: luna.hold)
        .animation(.settle, value: luna.showsDay)
        .animation(.easeOut(duration: 0.3), value: luna.awake)
        .environment(\.colorScheme, .dark)
    }

    /// One place for words: yours as you say them, then Luna's reply, then anything gone wrong.
    @ViewBuilder private var spoken: some View {
        if luna.typing != nil {
            TextField("", text: Binding(get: { luna.typing ?? "" }, set: { luna.typing = $0 }), prompt: Text("I’m listening. Talk, or type.").foregroundStyle(Color.faint))
                .textFieldStyle(.plain).font(.voice22).multilineTextAlignment(.center).tint(.white)
                .focused($typing).onAppear { typing = true }
                .onSubmit { luna.submit() }
                .onExitCommand { luna.putAway() }
        } else if let trouble = luna.trouble {
            Text(trouble).font(.row).transition(.arrive)
        } else if let say = luna.say {
            Text(say).font(.row).transition(.arrive)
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

struct DayView: View {
    let luna: Luna
    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 6) {
                Text(luna.day?.text("title") ?? "").font(.small).foregroundStyle(Color.quiet)
                // the headline's room is kept from the start, so nothing below it ever jumps
                (Text(luna.lede?.text("lead") ?? " ") + Text(" ") + Text(luna.lede?.text("rest") ?? "").foregroundStyle(Color.quiet))
                    .font(.headline34).lineSpacing(1).lineLimit(2, reservesSpace: true).fixedSize(horizontal: false, vertical: true)
                    .contentTransition(.opacity)
            }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(luna.rows) { row in
                    RowView(row: row, luna: luna).transition(.arrive)
                }
            }
        }
    }
}

struct RowView: View {
    let row: Row
    let luna: Luna
    @State private var hover = false

    private var done: Bool { row.flag("done") }
    private var waiting: Bool { ["leaving", "asking"].contains(row.text("state")) }
    private var urgent: Bool { row.kind == "task" && !done }
    private var moving: Glance? { luna.glanceInRow && luna.marked == row.id ? luna.glance : nil }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 16) {
            lead.frame(width: 46, alignment: .leading)
            Text(row.text("title")).font(.row).strikethrough(done, color: .faint)
                .foregroundStyle(done ? Color.faint : row.text("state") == "leaving" ? Color.quiet : Color.ink)
            Spacer(minLength: 12)
            if let to = moving?.to {
                // where it is going, shown in place while you are still saying it
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: "arrow.right").font(.system(size: 13, weight: .light)).foregroundStyle(Color.faint)
                    Text(to).font(.row).contentTransition(.numericText()).foregroundStyle(luna.soft ? Color.quiet : Color.ink)
                    if !luna.soft, let note = moving?.note { Text(note).font(.small).foregroundStyle(Color.quiet) }
                }
                .transition(.arrive)
            } else {
                Text(row.text("meta")).font(.small).foregroundStyle(urgent ? Color.amber : waiting ? Color.quiet : Color.faint).lineLimit(1)
            }
        }
        .padding(.vertical, 6.5)
        .background(alignment: .leading) {
            // what Luna thinks you mean, or what you are pointing at, catches the light
            RadialGradient(colors: [.white.opacity(luna.marked == row.id ? 0.17 : hover ? 0.08 : 0), .clear], center: .leading, startRadius: 0, endRadius: 420)
                .padding(.horizontal, -18).clipShape(RoundedRectangle(cornerRadius: 9))
        }
        .contentShape(Rectangle())
        .onHover { inside in
            hover = inside
            if inside { luna.pointing = row.id } else if luna.pointing == row.id { luna.pointing = nil }
        }
        .onTapGesture { if row.kind == "task" { luna.tick(row) } }
        .animation(.settle, value: hover)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(row.kind == "task" ? .isButton : [])
    }

    @ViewBuilder private var lead: some View {
        if row.kind == "task" {
            Bead(filled: done, hover: hover).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 2.5 }
        } else {
            Text(row.kind == "mail" ? "Reply" : row.text("time")).font(.small.monospacedDigit()).foregroundStyle(waiting ? Color.faint : Color.quiet)
        }
    }
}

/// The one material you press: a bead of light.
struct Bead: View {
    var filled: Bool
    var hover: Bool
    var body: some View {
        Circle()
            .fill(filled ? AnyShapeStyle(RadialGradient(colors: [.white, Color(red: 0.72, green: 0.82, blue: 1)], center: .init(x: 0.35, y: 0.28), startRadius: 0, endRadius: 12)) : AnyShapeStyle(Color.white.opacity(hover ? 0.18 : 0.001)))
            .strokeBorder(filled ? Color.clear : hover ? .white : Color.quiet, lineWidth: 1.25)
            .shadow(color: .white.opacity(filled ? 0.7 : hover ? 0.5 : 0), radius: filled ? 8 : 5)
            .frame(width: 15, height: 15)
            .scaleEffect(hover ? 1.18 : 1)
            .animation(.spring(response: 0.3, dampingFraction: 0.5), value: filled)
    }
}

struct GlanceLine: View {
    let glance: Glance
    let soft: Bool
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
        .frame(maxWidth: .infinity, alignment: glance.to == nil ? .center : .leading)
    }
}

/// A message still being written.
struct Draft: View {
    let text: String
    var body: some View {
        Text(text).font(.letter).lineSpacing(4).foregroundStyle(Color.quiet).fixedSize(horizontal: false, vertical: true)
    }
}

/// A message waiting for a yes. It sits on the line of light, not in a dialog.
struct Held: View {
    let hold: Hold
    let luna: Luna
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 3) {
                Text(hold.title).font(.small).foregroundStyle(Color.amber)
                ForEach(hold.fields, id: \.self) { field in
                    if field.count == 2 { Text("\(field[0]): \(field[1])").font(.small).foregroundStyle(Color.faint) }
                }
            }
            VStack(alignment: .leading, spacing: 9) {
                ForEach(Array(hold.body.enumerated()), id: \.offset) { _, paragraph in
                    Text(paragraph).font(.letter).lineSpacing(4).fixedSize(horizontal: false, vertical: true).contentTransition(.interpolate)
                }
            }
            HStack(spacing: 20) {
                Button(hold.yes) { luna.answer(true) }.buttonStyle(Drop())
                Button(hold.no) { luna.answer(false) }.buttonStyle(.plain).font(.row).foregroundStyle(Color.quiet)
                Spacer()
                Text(hold.practice ? "Practice only: this will not leave your Mac" : "Say “send it”, or say what to change").font(.small).foregroundStyle(Color.faint)
            }
        }
    }
}

/// A glossy drop of amber light: the only button that sends.
struct Drop: ButtonStyle {
    @State private var hover = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(.system(size: 17, weight: .semibold)).foregroundStyle(Color(red: 0.23, green: 0.12, blue: 0))
            .padding(.horizontal, 24).padding(.vertical, 9)
            .background {
                Capsule().fill(LinearGradient(colors: [Color(red: 1, green: 0.86, blue: 0.62), .amber, Color(red: 0.96, green: 0.6, blue: 0.24)], startPoint: .top, endPoint: .bottom))
                    .overlay(alignment: .top) { Capsule().fill(LinearGradient(colors: [.white.opacity(0.85), .white.opacity(0)], startPoint: .top, endPoint: .bottom)).frame(height: 14).padding(.horizontal, 7).padding(.top, 1.5) }
                    .shadow(color: .amber.opacity(hover ? 0.75 : 0.4), radius: hover ? 22 : 13)
            }
            .scaleEffect(configuration.isPressed ? 0.95 : hover ? 1.04 : 1)
            .onHover { hover = $0 }
            .animation(.spring(response: 0.28, dampingFraction: 0.55), value: hover)
            .animation(.spring(response: 0.2, dampingFraction: 0.6), value: configuration.isPressed)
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
                .transition(.arrive)
            }
        }
        .fixedSize().padding(.leading, 28).padding(.bottom, 16)
        .animation(.settle, value: moments)
    }
}
