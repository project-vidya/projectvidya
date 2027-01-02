import { startsFromClasses } from "@vidya/shared";
import { useQuery } from "@tanstack/react-query";
import { Award, Banknote, Bell, Bus, CalendarCheck, CalendarDays, CalendarMinus, CalendarOff, FileBadge, FileSpreadsheet, FileText, GraduationCap, Handshake, History, IdCard, Images, IndianRupee, KeyRound, Layers, LayoutDashboard, LibraryBig, ListOrdered, MessagesSquare, NotebookPen, ReceiptIndianRupee, School, ShieldCheck, Table2, UserRound, UserRoundCheck, UserRoundPen, UserRoundPlus, UsersRound } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Navigate, Route, Routes } from "react-router";
import { get, school } from "@/api";
import { leave } from "@/common/AskLeave";
import { Audit } from "@/common/Audit";
import { Shell, type NavItem } from "@/common/Shell";
import { localName } from "@/i18n";
import { AccountPage } from "./Account";
import { AdmissionsPage, useNewEnquiries } from "./Admissions";
import { AttendancePage } from "./Attendance";
import { BusesPage } from "./Buses";
import { CalendarPage } from "./Calendar";
import { CertificatesPage, loadCertificates } from "./Certificates";
import { PtmPage } from "./Ptm";
import { EventsPage } from "./Events";
import { ClassPage } from "./Classes";
import { ClassTestsPage } from "./ClassTests";
import { CodesPage, seesCodes } from "./Codes";
import { StartPage } from "./Dashboard";
import { FeesPages } from "./Fees";
import { GradebookPage } from "./Gradebook";
import { ReportCardsPage } from "./ReportCards";
import { HomeworkPage } from "./Homework";
import { ImportPage } from "./Import";
import { LibraryPage } from "./Library";
import { OpenAsHost, OpenAsSessions } from "./OpenAs";
import { NotificationsPage } from "./Notifications";
import { ParentRequestsPage, loadRequests } from "./ParentRequests";
import { StaffPage, StudentsPage } from "./People";
import { PayrollPages } from "./Payroll";
import { PlanPage } from "./Plan";
import { RequestsPage } from "./Requests";
import { RightsPage } from "./Rights";
import { SetupPage } from "./Setup";
import { StaffAttendancePage } from "./StaffAttendance";
import { StaffLeavePage } from "./StaffLeave";
import { StudentLeavePage, loadStudentLeaves } from "./StudentLeave";
import { SyllabusPage } from "./Syllabus";
import { SubstitutesPage } from "./Substitutes";
import { loadLeaves } from "./leaves";
import { TimetablePage } from "./Timetable";
import { VidyaBillPage } from "./VidyaBill";
import { SchoolSession, logout, may, useMe, uses } from "./session";

const loadAudit = (before_id?: number) => get(school.GET("/api/v1/audit-logs", { params: { query: { before_id } } }));

function Panel() {
  const { t } = useTranslation();
  const me = useMe();
  // The dashboard knows how many people wait for a password
  const d = useQuery({ queryKey: ["admin", "dashboard"], queryFn: () => get(school.GET("/api/v1/dashboard")), enabled: may(me, "SEE_SCHOOL") && may(me, "MANAGE_LOGINS") });
  const seesLeave = may(me, "SEE_STAFF_LEAVE") && uses(me, "STAFF_LEAVE");
  const waiting = useQuery({ queryKey: ["admin", "staff-leave", "waiting"], queryFn: () => loadLeaves(false, { status: "PENDING", size: 1 }), enabled: seesLeave });
  // Of students: those that this person can answer
  const seesStudentLeave = may(me, "SEE_STUDENT_LEAVE") && uses(me, "ATTENDANCE");
  const students = useQuery({ queryKey: ["admin", "student-leave", "waiting"], queryFn: () => loadStudentLeaves(false, { status: "PENDING", size: 1 }), enabled: seesStudentLeave });
  // The server checks every one of these again. A part that is off has no line in the menu, but its page still opens to look at what is there
  const requests = useQuery({ queryKey: ["admin", "parent-requests", "waiting"], queryFn: () => loadRequests(false, { status: "WAITING", size: 1 }), enabled: may(me, "SEE_REQUESTS") && uses(me, "REQUESTS") });
  const certificates = useQuery({ queryKey: ["admin", "certificates", "waiting"], queryFn: () => loadCertificates(false, { state: "WAITING", size: 1 }), enabled: may(me, "ISSUE_CERTIFICATES") && uses(me, "CERTIFICATES") });
  const enquiries = useNewEnquiries(may(me, "MANAGE_ADMISSIONS") && uses(me, "ENQUIRIES"));
  const work = [
    { show: startsFromClasses(me), path: "", icon: LayoutDashboard, text: "home", page: <StartPage /> },
    { show: may(me, "SEE_STUDENTS"), path: "students", icon: GraduationCap, text: "students", page: <StudentsPage /> },
    { show: may(me, "MANAGE_ADMISSIONS"), path: "admissions", icon: UserRoundPlus, text: "admissions", page: <AdmissionsPage />, module: "ENQUIRIES" as const, count: enquiries.data?.new },
    { show: seesCodes(me), path: "codes", icon: IdCard, text: "codes", page: <CodesPage /> },
    { show: may(me, "SEE_ATTENDANCE"), path: "attendance", icon: CalendarCheck, text: "attendance", page: <AttendancePage />, module: "ATTENDANCE" as const },
    { show: may(me, "SEE_STUDENT_LEAVE"), path: "student-leave", icon: CalendarMinus, text: "studentLeave", page: <StudentLeavePage />, module: "ATTENDANCE" as const, count: students.data?.waiting },
    // Everybody may look
    { show: true, path: "calendar", icon: CalendarDays, text: "calendar", page: <CalendarPage />, module: "CALENDAR" as const },
    { show: true, path: "events", icon: Images, text: "events", page: <EventsPage />, module: "EVENTS" as const },
    { show: may(me, "SEE_TIMETABLE"), path: "timetable", icon: Table2, text: "timetable", page: <TimetablePage />, module: "TIMETABLE" as const },
    { show: may(me, "SEE_TIMETABLE"), path: "substitutes", icon: UserRoundPen, text: "substitutes", page: <SubstitutesPage />, module: "STAFF_LEAVE" as const, also: "TIMETABLE" as const },
    { show: may(me, "SEE_HOMEWORK"), path: "homework", icon: NotebookPen, text: "homework", page: <HomeworkPage />, module: "ASSIGNMENTS" as const },
    { show: may(me, "SEE_MARKS"), path: "gradebook", icon: Award, text: "gradebook", page: <GradebookPage />, module: "EXAMS" as const },
    { show: may(me, "SEE_SCHOOL") || may(me, "SEE_STUDENTS"), path: "syllabus", icon: ListOrdered, text: "syllabus", page: <SyllabusPage />, module: "STUDY" as const },
    { show: may(me, "WRITE_REMARKS") || may(me, "PUBLISH_REPORT_CARDS"), path: "report-cards", icon: FileText, text: "reportCards", page: <ReportCardsPage />, module: "EXAMS" as const },
    { show: may(me, "SEE_LIBRARY"), path: "library", icon: LibraryBig, text: "library", page: <LibraryPage />, module: "LIBRARY" as const },
    { show: may(me, "SEE_REQUESTS"), path: "parent-requests", icon: MessagesSquare, text: "parentRequests", page: <ParentRequestsPage />, module: "REQUESTS" as const, count: requests.data?.waiting },
    { show: may(me, "ISSUE_CERTIFICATES"), path: "certificates", icon: FileBadge, text: "certificates", page: <CertificatesPage />, module: "CERTIFICATES" as const, count: certificates.data?.waiting },
    { show: may(me, "SEE_PTM") || may(me, "SETUP_PTM"), path: "ptm", icon: Handshake, text: "ptm", page: <PtmPage />, module: "PTM" as const },
    { show: may(me, "SEE_FEES"), path: "fees", icon: IndianRupee, text: "fees", page: <FeesPages />, module: "FEE_RECORDS" as const, deep: true },
    { show: may(me, "SEE_STAFF"), path: "staff", icon: UsersRound, text: "staff", page: <StaffPage /> },
    { show: may(me, "SEE_STAFF_ATTENDANCE"), path: "staff-attendance", icon: UserRoundCheck, text: "staffAttendance", page: <StaffAttendancePage />, module: "STAFF_ATTENDANCE" as const },
    { show: may(me, "SEE_STAFF_LEAVE"), path: "staff-leave", icon: CalendarOff, text: "staffLeave", page: <StaffLeavePage />, module: "STAFF_LEAVE" as const, count: waiting.data?.total },
    // With pages below it
    { show: may(me, "SEE_SALARIES"), path: "payroll", icon: Banknote, text: "payroll", page: <PayrollPages />, module: "PAYROLL" as const, deep: true },
    { show: may(me, "SEE_SCHOOL"), path: "setup", icon: School, text: "setup", page: <SetupPage /> },
    { show: may(me, "SEE_BUSES"), path: "buses", icon: Bus, text: "buses", page: <BusesPage />, module: "BUSES" as const },
    { show: may(me, "SEND_NOTIFICATIONS"), path: "notifications", icon: Bell, text: "notifications", page: <NotificationsPage />, module: "NOTICES" as const },
    { show: may(me, "CHANGE_STUDENTS") || may(me, "CHANGE_STAFF"), path: "import", icon: FileSpreadsheet, text: "import", page: <ImportPage /> },
    { show: may(me, "MANAGE_LOGINS"), path: "requests", icon: KeyRound, text: "requests", page: <RequestsPage />, count: d.data?.password_requests },
    { show: may(me, "CHANGE_PERMISSIONS"), path: "rights", icon: ShieldCheck, text: "rights", page: <RightsPage /> },
    { show: may(me, "CHANGE_PERMISSIONS"), path: "plan", icon: Layers, text: "plan", page: <PlanPage /> },
    { show: may(me, "SEE_SCHOOL"), path: "vidya-bill", icon: ReceiptIndianRupee, text: "vidyaBill", page: <VidyaBillPage /> },
    { show: me.roles.some((role) => role === "SCHOOL_ADMIN" || role === "PRINCIPAL"), path: "open-as-sessions", icon: History, text: "openAsSessions", page: <OpenAsSessions /> },
    { show: may(me, "SEE_LOG"), path: "audit", icon: History, text: "audit", page: <Audit area="admin" load={loadAudit} /> },
  ].filter((p) => p.show);
  const inMenu = work.filter((p) => (!p.module || uses(me, p.module)) && (!p.also || uses(me, p.also)));
  // Opened from the first page, so without a line of its own
  const inside = [
    ...(startsFromClasses(me) ? [{ path: "class", page: <ClassPage />, deep: false }] : []),
    // From the page of a class or the gradebook
    ...(may(me, "SEE_MARKS") ? [{ path: "class-tests", page: <ClassTestsPage />, deep: false }] : []),
  ];
  const account = { path: "account", icon: UserRound, text: "account", page: <AccountPage onlyPage={inMenu.every((p) => p.path === "calendar")} />, count: undefined, deep: false };
  const items: NavItem[] = [...inMenu, account].map((p) => ({ to: `/admin/${p.path}`.replace(/\/$/, ""), text: t(`nav.${p.text}`), icon: p.icon, count: p.count, deep: p.deep }));
  return (
    <Shell title={localName(me.school)} subtitle={me.name} items={items} onLogout={() => leave(() => void logout())}>
      <Routes>
        {[...work, ...inside, account].map((p) => <Route key={p.path} path={p.deep ? `${p.path}/*` : p.path} element={p.page} />)}
        <Route path="*" element={<Navigate to={items[0]!.to} replace />} />
      </Routes>
    </Shell>
  );
}

export default function Admin() {
  return <SchoolSession><OpenAsHost><Panel /></OpenAsHost></SchoolSession>;
}
