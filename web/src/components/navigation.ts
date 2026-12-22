export const navigationGroups = [
  {
    label: "Workspace",
    links: [
      ["dashboard", "Dashboard"],
      ["workspace", "My Workspace"],
      ["calendar", "Calendar"],
    ],
  },
  {
    label: "Operations",
    links: [
      ["tickets", "Tickets"],
      ["tasks", "Tasks"],
      ["projects", "Projects"],
      ["problems", "Problems"],
      ["changes", "Changes"],
      ["findings", "Findings"],
      ["risks", "Risks"],
      ["maintenance", "Preventive Maintenance"],
    ],
  },
  {
    label: "Resources",
    links: [
      ["knowledge", "Knowledge Base"],
      ["applications", "Application Hub"],
    ],
  },
  {
    label: "Administration",
    links: [
      ["reports", "Reports & Analytics"],
      ["activity", "Activity Logs"],
      ["settings", "Settings"],
      ["overview", "Development overview"],
    ],
  },
] as const;
