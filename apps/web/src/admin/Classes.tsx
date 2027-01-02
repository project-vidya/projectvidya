import {
  attendanceText, classLabel, comingLessons, dayText, dueText, indiaDay, indiaTime, isOn, lessonText, localTitle, opens, teacherText, timeText, weekdayText, whyClosed, hasOwnWeek, startsFromClasses, textParts,
  type ActivityRow, type ClassCard, type Coming, type Schema,
} from "@vidya/shared";
import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { ArrowLeft, CalendarCheck, ClipboardList, CalendarDays, CalendarMinus, ChevronRight, GraduationCap, MessageSquare, NotebookPen, Send, Table2, type LucideIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link, useSearchParams } from "react-router";
import { get, school } from "@/api";
import { Heading } from "@/common/DataTable";
import { Empty, Load, Problem, Spinner } from "@/common/states";
import { Button, buttonVariants } from "@/components/ui/button";
import { localName, number, when } from "@/i18n";
import { cn } from "@/lib/utils";
import { OptionalSubjects } from "./ClassSubjects";
import { may, useMe, uses } from "./session";

type Classes = Schema["MyClasses"];
const MINUTE_MS = 60_000;

/** The day and the time in India, such as 08:30. A page left open goes on with them. */
function useNow() {
  const now = () => `${indiaDay(Date.now())} ${indiaTime(Date.now())}`;
  const [text, setText] = useState(now);
  useEffect(() => {
    const timer = setInterval(() => setText(now()), 10_000);
    return () => clearInterval(timer);
  }, []);
  const [today = "", time = ""] = text.split(" ");
  return { today, time };
}

/** The classes somebody can open. For all pages that let one be chosen, too */
export const useClasses = () =>
  useQuery({ queryKey: ["admin", "my-classes"], queryFn: () => get(school.GET("/api/v1/me/classes")), enabled: startsFromClasses(useMe()), staleTime: 5_000, refetchInterval: MINUTE_MS, refetchOnMount: "always" });

const pageOf = (id: number) => `/admin/class?id=${id}`;
const box = "rounded-xl border p-4";

// ── The first page ──────────────────────────────────────────────────────────

/** The own lessons, the own classes, and all others. */
export function StartClasses() {
  const { t } = useTranslation();
  const me = useMe();
  const q = useClasses();
  const setsUp = may(me, "CHANGE_CLASSES");
  return (
    <Load q={q}>
      {(d) => {
        const own = d.classes.filter((x) => x.mine);
        const all = own.length < d.classes.length;
        return (
          <>
            {hasOwnWeek(me) && <MyLessons classes={d.classes} />}
            {own.length > 0 && <Part title={t("attendance.myClasses")}><Cards d={d} cards={own} own /></Part>}
            {all && <Part title={t(own.length ? "people.allClasses" : "dashboard.classes")}><Cards d={d} cards={d.classes} /></Part>}
            {!d.classes.length && (
              <div className="rounded-xl border">
                <Empty title={t(may(me, "SEE_SCHOOL") ? "classes.noneAtAll" : "classes.noClass")} text={setsUp || may(me, "SEE_SCHOOL") ? undefined : t("classes.noClassText")}>
                  {setsUp && <Link to="/admin/setup" className={buttonVariants({ size: "lg", className: "mt-3" })}>{t("nav.setup")}</Link>}
                </Empty>
              </div>
            )}
          </>
        );
      }}
    </Load>
  );
}

const Part = ({ title, children }: { title: string; children: ReactNode }) => <section className="grid min-w-0 content-start gap-3"><h2 className="text-xl font-bold">{title}</h2>{children}</section>;

/** One for each class. `own`: with what this person teaches there. */
function Cards({ d, cards, own }: { d: Classes; cards: ClassCard[]; own?: boolean }) {
  const { t } = useTranslation();
  const me = useMe();
  const { today, time } = useNow();
  return (
    <ul className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
      {cards.map((x) => {
        const lines = [
          own && [x.subjects.map(localName).join(", "), x.class_teacher_is_me && t("classes.youLead")].filter(Boolean).join(". "),
          lessonText(d, x, today, time), !x.class_teacher_is_me && teacherText(x, me), x.students != null && t("classes.students", { n: number(x.students) }),
        ].filter(Boolean);
        const attendance = attendanceText(x);
        return (
          <li key={x.section_id}>
            <Link to={pageOf(x.section_id)} className={`${box} flex h-full justify-between gap-2 transition-colors hover:border-primary`}>
              <span className="grid min-w-0 content-start gap-0.5 break-words tabular-nums">
                <b className="text-2xl leading-tight"><span className="sr-only">{t("people.class")} </span>{classLabel(x)}</b>
                {attendance && <span className={cn("font-semibold", !x.attendance?.saved && !x.closed && "text-primary")}>{attendance}</span>}
                {lines.map((line, i) => <span key={i} className="text-sm text-muted-foreground">{line}</span>)}
              </span>
              <ChevronRight className="mt-1.5 size-5 shrink-0 text-primary" aria-hidden />
            </Link>
          </li>
        );
      })}
    </ul>
  );
}

/** The lesson of a teacher that is on or comes next, and what is left of today. */
function MyLessons({ classes }: { classes: ClassCard[] }) {
  const { t } = useTranslation();
  const me = useMe();
  const { today, time } = useNow();
  const week = useQuery({ queryKey: ["admin", "timetable", "mine"], queryFn: () => get(school.GET("/api/v1/me/timetable")), refetchInterval: 5 * MINUTE_MS }).data;
  const calendar = useQuery({
    queryKey: ["admin", "calendar", "current"], queryFn: () => get(school.GET("/api/v1/calendar", { params: { query: { year: undefined } } })), enabled: uses(me, "CALENDAR"),
  }).data;
  if (!week?.periods.length) return null;
  if (!week.lessons.length && !week.covering.length) return <p className="text-muted-foreground">{t("timetable.noneMine")}</p>;
  const closedToday = week.today === today ? week.closed_today : undefined;
  const isClosed = (on: string, section: number) =>
    on === today ? !!closedToday || !!classes.find((x) => x.section_id === section)?.closed : !!calendar?.closed.some((x) => x.on === on);
  const { first, rest } = comingLessons(week, today, time, isClosed);
  const later = !!first && first.on !== today;
  const to = ({ lesson }: Coming) => (classes.some((x) => x.section_id === lesson.section_id) ? pageOf(lesson.section_id) : undefined);
  const line = "flex min-w-0 items-center justify-between gap-3";
  const facts = ({ lesson: l }: Coming) => [localName({ name: l.subject, name_hi: l.subject_hi }), l.room && t("timetable.room", { room: l.room }), l.instead_of && t("timetable.insteadOf", { name: l.instead_of })].filter(Boolean).join(", ");
  const times = ({ period: p }: Coming) => `${timeText(p.starts_at)} - ${timeText(p.ends_at)}`;
  return (
    <section className="grid gap-3">
      {(!first || later) && <p className="font-semibold">{closedToday ? t("timetable.closed", { why: whyClosed(closedToday) }) : t("classes.nothingLeft")}</p>}
      {first && (
        <Go to={to(first)} className={`${line} rounded-xl bg-black p-5 text-white`}>
          <span className="grid min-w-0 gap-1 break-words">
            <span className="flex flex-wrap items-center gap-3 tabular-nums"><b className="rounded-lg bg-white px-2.5 py-0.5 text-black">{t(first.now ? "timetable.now" : "classes.next")}</b> {later && `${weekdayText(first.on)}, ${dayText(first.on)}, `}{times(first)}</span>
            <b className="text-2xl">{t("attendance.of", { label: classLabel(first.lesson) })}</b>
            <span>{facts(first)}</span>
          </span>
        </Go>
      )}
      {rest.length > 0 && (
        <>
          <h2 className="text-xl font-bold">{t("classes.rest")}</h2>
          <ul className="divide-y rounded-xl border">
            {rest.map((x) => (
              <li key={`${x.period.id} ${x.lesson.section_id}`}>
                <Go to={to(x)} className={`${line} px-4 py-3 hover:bg-secondary`}>
                  <span className="grid min-w-0 gap-x-4 break-words sm:flex sm:items-baseline">
                    <span className="shrink-0 tabular-nums sm:w-44">{times(x)}</span>
                    <b className="shrink-0">{t("attendance.of", { label: classLabel(x.lesson) })}</b>
                    <span>{facts(x)}{x.lesson.covered_by && `. ${t("timetable.coveredBy", { name: x.lesson.covered_by, day: dayText(x.on) })}`}</span>
                  </span>
                </Go>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

/** Leads to a class, or only shows when this person cannot open it. */
const Go = ({ to, className, children }: { to?: string; className: string; children: ReactNode }) =>
  to ? <Link to={to} className={className}>{children}<ChevronRight className="size-5 shrink-0" aria-hidden /></Link> : <div className={className}>{children}</div>;

// ── One class ───────────────────────────────────────────────────────────────

export function ClassPage() {
  const { t } = useTranslation();
  const [params] = useSearchParams();
  const id = Number(params.get("id"));
  const q = useClasses();
  return (
    <>
      <Link to="/admin" className={cn(buttonVariants({ variant: "outline" }), "h-11 justify-self-start")}><ArrowLeft aria-hidden /> {t("classes.all")}</Link>
      <Load q={q}>
        {(d) => {
          const card = d.classes.find((x) => x.section_id === id);
          return card ? <One key={id} d={d} card={card} /> : <div className="rounded-xl border"><Empty title={t("classes.gone")} text={t("classes.goneText")} /></div>;
        }}
      </Load>
    </>
  );
}

function One({ d, card }: { d: Classes; card: ClassCard }) {
  const { t } = useTranslation();
  const me = useMe();
  const { today, time } = useNow();
  const id = card.section_id;
  const facts = [
    card.class_teacher_is_me ? t("classes.youLead") : teacherText(card, me), card.students != null && t("classes.students", { n: number(card.students) }), card.subjects.map(localName).join(", "),
  ].filter(Boolean);
  const attendance = attendanceText(card);
  const parts: [show: boolean, LucideIcon, text: string, to: string, small?: string][] = [
    [opens(card, "ATTENDANCE"), CalendarCheck, "nav.attendance", `/admin/attendance?${new URLSearchParams({ on: d.today, section: String(id) })}`, attendance],
    [opens(card, "LEAVE"), CalendarMinus, "nav.studentLeave", `/admin/student-leave?section=${id}`],
    [opens(card, "CLASS_TESTS"), ClipboardList, "classTests.title", `/admin/class-tests?section=${id}`],
    [opens(card, "ASSIGNMENTS"), NotebookPen, "nav.homework", `/admin/homework?section=${id}`],
    [opens(card, "STUDENTS"), GraduationCap, "nav.students", `/admin/students?class=${card.class_id}&section=${id}`],
    // The page of the timetable is for the office. A teacher has the lessons of today below
    [opens(card, "TIMETABLE") && may(me, "SEE_TIMETABLE"), Table2, "nav.timetable", `/admin/timetable?section=${id}`],
  ];
  const lessons = d.periods.flatMap((period) => card.lessons.filter((l) => l.period_id === period.id).map((lesson) => ({ period, lesson })));
  return (
    <>
      <Heading title={t("attendance.of", { label: classLabel(card) })} text={facts.join(". ")}>
        <div className="flex flex-wrap gap-2">
          {may(me, "SEND_NOTIFICATIONS") && uses(me, "NOTICES") && <Link to={`/admin/notifications?section=${id}`} className={cn(buttonVariants({ variant: "outline" }), "h-11")}><Send aria-hidden /> {t("classes.message")}</Link>}
        </div>
      </Heading>
      {parts.some(([show]) => show) && (
        <nav aria-label={t("attendance.of", { label: classLabel(card) })} className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          {parts.filter(([show]) => show).map(([, Icon, text, to, small]) => (
            <Link key={text} to={to} state="opened" className={`${box} grid content-start gap-1 transition-colors hover:border-primary`}>
              <Icon className="size-6 text-primary" aria-hidden />
              <b className="mt-1 text-lg">{t(text)}</b>
              {small && <span className="text-sm text-muted-foreground tabular-nums">{small}</span>}
            </Link>
          ))}
        </nav>
      )}
      <div className="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_22rem]">
        <Part title={t("classes.feed.title")}><Feed section={id} seesAttendance={opens(card, "ATTENDANCE")} today={today} /></Part>
        {opens(card, "TIMETABLE") && (
          <Part title={t("attendance.today")}>
            {card.closed ? <p>{t("timetable.closed", { why: whyClosed(card.closed) })}</p> : !lessons.length ? <p className="text-muted-foreground">{t("classes.noneToday")}</p> : (
              <ul className="divide-y overflow-hidden rounded-xl border">
                {lessons.map(({ period: p, lesson: l }) => {
                  const now = d.today === today && isOn(p, time);
                  return (
                    <li key={p.id} className={cn("flex gap-3 px-4 py-2.5", now && "bg-black text-white")}>
                      <span className="w-20 shrink-0 text-sm tabular-nums">{timeText(p.starts_at)}</span>
                      <span className="min-w-0 break-words">
                        <b className="block">{localName({ name: l.subject, name_hi: l.subject_hi })}{now && `, ${t("timetable.now")}`}</b>
                        <span className="block text-sm">{[l.teacher ?? t("timetable.noTeacher"), l.room && t("timetable.room", { room: l.room })].filter(Boolean).join(", ")}</span>
                        {l.covered_by && <span className="block text-sm font-semibold">{t("timetable.coveredBy", { name: l.covered_by, day: dayText(d.today) })}</span>}
                      </span>
                    </li>
                  );
                })}
              </ul>
            )}
          </Part>
        )}
      </div>
      {opens(card, "STUDENTS") && <OptionalSubjects section={id} />}
    </>
  );
}

// ── What happened ───────────────────────────────────────────────────────────

function Feed({ section, seesAttendance, today }: { section: number; seesAttendance: boolean; today: string }) {
  const { t } = useTranslation();
  const q = useInfiniteQuery({
    queryKey: ["admin", "class-activity", section],
    queryFn: ({ pageParam }) => get(school.GET("/api/v1/sections/{id}/activity", { params: { path: { id: section }, query: { before: pageParam } } })),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (last) => (last.more ? last.rows.at(-1)?.key : undefined),
    refetchOnMount: "always",
  });
  if (q.isPending) return <Spinner />;
  if (!q.data) return <Problem error={q.error} retry={() => void q.refetch()} />;
  // A new one pushes others on to the next page, where they come a second time
  const rows = [...new Map(q.data.pages.flatMap((p) => p.rows).map((r) => [r.key, r])).values()];
  if (!rows.length) return <div className="rounded-xl border"><Empty title={t("classes.feed.none")} text={t("classes.feed.noneText")} /></div>;
  return (
    <>
      <ul className="divide-y rounded-xl border">{rows.map((r) => <Happened key={r.key} row={r} section={section} seesAttendance={seesAttendance} today={today} />)}</ul>
      {q.hasNextPage && <Button variant="outline" className="h-11 justify-self-start" disabled={q.isFetchingNextPage} onClick={() => void q.fetchNextPage()}>{t(q.isFetchingNextPage ? "app.loading" : "app.older")}</Button>}
    </>
  );
}

function Happened({ row: { at, what }, section, seesAttendance, today }: { row: ActivityRow; section: number; seesAttendance: boolean; today: string }) {
  const { t } = useTranslation();
  switch (what.kind) {
    case "ASSIGNMENT":
      return (
        <Item icon={NotebookPen} head={t("classes.feed.ASSIGNMENT")} title={what.title} to={`/admin/homework?section=${section}&id=${what.id}`} at={t("classes.feed.by", { by: what.by, at: when(at) })}>
          <p>{localName({ name: what.subject, name_hi: what.subject_hi })}. {t("homework.due", { day: dueText(what.due_on, today) })}</p>
        </Item>
      );
    case "ATTENDANCE":
      return (
        <Item
          icon={CalendarCheck} head={t(what.corrected ? "classes.feed.corrected" : "classes.feed.ATTENDANCE", { day: dayText(what.on) })} at={t("classes.feed.by", { by: what.by, at: when(at) })}
          title={what.counts.absent ? t("classes.absent", { n: number(what.counts.absent) }) : t("classes.nobodyAbsent")}
          to={seesAttendance ? `/admin/attendance?${new URLSearchParams({ on: what.on, section: String(section) })}` : undefined}
        />
      );
    case "MESSAGE":
      return (
        <Item icon={MessageSquare} head={t("classes.feed.MESSAGE")} title={what.title} at={when(at)}>
          <p className="whitespace-pre-line">{textParts(what.body).map((x, i) => (x.link ? <a key={i} href={x.link} target="_blank" rel="noreferrer" className="font-semibold text-primary underline underline-offset-4">{x.text}</a> : x.text))}</p>
        </Item>
      );
    case "CALENDAR":
      return (
        <Item icon={CalendarDays} head={t(`classes.feed.${what.entry}`)} title={localTitle(what)} to="/admin/calendar" at={when(at)}>
          <p className="tabular-nums">{what.from_date === what.to_date ? dayText(what.from_date) : t("calendar.fromTo", { from: dayText(what.from_date), to: dayText(what.to_date) })}</p>
        </Item>
      );
  }
}

function Item({ icon: Icon, head, title, at, to, children }: { icon: LucideIcon; head: string; title: string; at: string; to?: string; children?: ReactNode }) {
  return (
    <li className="flex gap-3 p-4">
      <Icon className="mt-1 size-5 shrink-0 text-primary" aria-hidden />
      <div className="grid min-w-0 gap-0.5 break-words">
        <p className="text-sm text-muted-foreground">{head}</p>
        {to ? <Link to={to} state="opened" className="justify-self-start text-base font-bold underline-offset-4 hover:underline">{title}</Link> : <p className="text-base font-bold">{title}</p>}
        {children}
        <p className="text-sm text-muted-foreground tabular-nums">{at}</p>
      </div>
    </li>
  );
}
