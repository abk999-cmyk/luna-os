// A read-only copy of the next two weeks of the Mac's own calendar, made only when asked
// for from the menu. It is handed to the core in memory. Nothing is written to disk, and
// nothing here can change an event.

import EventKit

enum RealCalendar {
    static func copy() async -> [[String: Any]]? {
        let store = EKEventStore()
        guard (try? await store.requestFullAccessToEvents()) == true else { return nil }
        let start = Calendar.current.startOfDay(for: .now)
        guard let end = Calendar.current.date(byAdding: .day, value: 14, to: start) else { return nil }
        let day = Date.VerbatimFormatStyle(format: "\(year: .defaultDigits)-\(month: .twoDigits)-\(day: .twoDigits)", timeZone: .current, calendar: .current)
        let time = Date.VerbatimFormatStyle(format: "\(hour: .twoDigits(clock: .twentyFourHour, hourCycle: .zeroBased)):\(minute: .twoDigits)", timeZone: .current, calendar: .current)
        return store.events(matching: store.predicateForEvents(withStart: start, end: end, calendars: nil))
            .filter { !$0.isAllDay && $0.startDate >= start }
            .enumerated().map { i, event in
                let others = (event.attendees ?? []).filter { !$0.isCurrentUser }.compactMap(\.name)
                return [
                    "id": "cal-\(i)",
                    "day": event.startDate.formatted(day), "time": event.startDate.formatted(time),
                    "minutes": max(5, Int(event.endDate.timeIntervalSince(event.startDate) / 60)),
                    "title": event.title ?? "Untitled", "place": event.location?.components(separatedBy: "\n").first ?? "",
                    "with": others.first as Any? ?? NSNull(),
                ]
            }
    }
    static var today: String { Date.now.formatted(Date.VerbatimFormatStyle(format: "\(year: .defaultDigits)-\(month: .twoDigits)-\(day: .twoDigits)", timeZone: .current, calendar: .current)) }
}
