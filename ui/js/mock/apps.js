// Mock for the Uninstall apps tab. "uninstalling" an app drops it from this list only.
// "Kept Example" stands for an uninstaller the user cancels.
const app = (id, name, publisher, version, installDate, mb, extra = {}) => ({
  id: `HKLM64\\${id}`, name, publisher, version, installDate,
  size: mb ? mb * 1048576 : null, iconPath: null, perUser: false, canUninstall: true, ...extra,
});

let apps = [
  app('Atlas', 'Atlas Editor', 'Northwind Tools', '4.2.1', '2026-09-14', 640),
  app('Beacon', 'Beacon Chat', 'Contoso', '1.9.0', '2026-11-02', 210),
  app('Cedar', 'Cedar Runtime', 'Fabrikam', '14.40', '2024-03-30', 24),
  app('Delta', 'Delta Game', '', '', null, 38000),
  app('Kept', 'Kept Example', 'Contoso', '2.0', '2025-06-18', null),
  app('Locked', 'Locked Driver Pack', 'Tailspin', '31.0.15', '2026-01-09', 850, { canUninstall: false }),
];

export default {
  async list_installed_apps(_args, ctx) {
    await ctx.delay(60);
    return apps.map((a) => ({ ...a }));
  },
  async uninstall_app({ id }, ctx) {
    await ctx.delay(400);
    const found = apps.find((a) => a.id === id);
    if (!found) throw 'That app is no longer in the list. Refresh and try again.';
    if (found.name === 'Kept Example') return { removed: false };
    apps = apps.filter((a) => a.id !== id);
    return { removed: true };
  },
};
