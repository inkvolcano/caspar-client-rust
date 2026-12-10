// Win32 half of the Windows side-by-side driver (work item 373): window
// placement, mouse and keys, screen grabs, and the display's resolution and
// scale. driver.ps1 compiles it with Add-Type; UI Automation lookups stay in
// PowerShell. Every call runs per-monitor DPI aware, so every number here is
// a physical pixel, as on nick's 250 % screen.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class CasparDriver
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct DEVMODE
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
        public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra;
        public int dmFields;
        public int dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput;
        public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
        public short dmLogPixels;
        public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency;
        public int dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct LUID { public uint Low; public int High; }

    [StructLayout(LayoutKind.Sequential)]
    struct HEADER { public int type; public int size; public LUID adapterId; public uint id; }

    [StructLayout(LayoutKind.Sequential)]
    struct DPI_GET { public HEADER header; public int minRel, curRel, maxRel; }

    [StructLayout(LayoutKind.Sequential)]
    struct DPI_SET { public HEADER header; public int rel; }

    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int cmd);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point p);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string device, int mode, ref DEVMODE dm);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsEx(string device, ref DEVMODE dm, IntPtr hwnd, uint flags, IntPtr param);
    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint paths, out uint modes);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint paths, byte[] pathInfo, ref uint modes, byte[] modeInfo, IntPtr topology);
    [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(ref DPI_GET info);
    [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(ref DPI_SET info);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out RECT rect, int size);

    // The scales Windows offers, in the order DisplayConfig counts them.
    static readonly int[] Scales = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };

    public static void Aware() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }

    public static int[] Screen() { Aware(); return new[] { GetSystemMetrics(0), GetSystemMetrics(1) }; }

    /// Every mode the primary display offers, "WxH".
    public static List<string> Modes()
    {
        var seen = new List<string>();
        var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
        for (int i = 0; EnumDisplaySettings(null, i, ref dm); i++)
        {
            var m = dm.dmPelsWidth + "x" + dm.dmPelsHeight;
            if (!seen.Contains(m)) seen.Add(m);
        }
        return seen;
    }

    /// Sets the primary display to w x h; DISP_CHANGE_* (0 = done).
    public static int SetResolution(int w, int h)
    {
        var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
        EnumDisplaySettings(null, -1, ref dm);
        dm.dmPelsWidth = w; dm.dmPelsHeight = h; dm.dmFields = 0x80000 | 0x100000;
        return ChangeDisplaySettingsEx(null, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
    }

    static bool FirstSource(out LUID adapter, out uint id)
    {
        adapter = new LUID(); id = 0;
        uint np, nm;
        if (GetDisplayConfigBufferSizes(2, out np, out nm) != 0 || np == 0) return false;
        var paths = new byte[np * 72]; var modes = new byte[nm * 64];
        if (QueryDisplayConfig(2, ref np, paths, ref nm, modes, IntPtr.Zero) != 0 || np == 0) return false;
        adapter.Low = BitConverter.ToUInt32(paths, 0);
        adapter.High = BitConverter.ToInt32(paths, 4);
        id = BitConverter.ToUInt32(paths, 8);
        return true;
    }

    /// The primary display's scale in percent and the range Windows allows
    /// at its resolution: { current, min, max, recommended }, or null.
    public static int[] GetScale()
    {
        LUID a; uint id;
        if (!FirstSource(out a, out id)) return null;
        var g = new DPI_GET();
        g.header.type = -3; g.header.size = Marshal.SizeOf(typeof(DPI_GET)); g.header.adapterId = a; g.header.id = id;
        if (DisplayConfigGetDeviceInfo(ref g) != 0) return null;
        int rec = Math.Abs(g.minRel);
        Func<int, int> at = i => Scales[Math.Max(0, Math.Min(Scales.Length - 1, i))];
        return new[] { at(rec + g.curRel), at(0), at(rec + g.maxRel), at(rec) };
    }

    /// Sets the primary display's scale (percent) the way Settings > Display
    /// does, without signing out; 0 when Windows took it.
    public static int SetScale(int percent)
    {
        LUID a; uint id;
        if (!FirstSource(out a, out id)) return -1;
        var g = new DPI_GET();
        g.header.type = -3; g.header.size = Marshal.SizeOf(typeof(DPI_GET)); g.header.adapterId = a; g.header.id = id;
        if (DisplayConfigGetDeviceInfo(ref g) != 0) return -2;
        int want = Array.IndexOf(Scales, percent);
        if (want < 0) return -3;
        var s = new DPI_SET();
        s.header.type = -4; s.header.size = Marshal.SizeOf(typeof(DPI_SET)); s.header.adapterId = a; s.header.id = id;
        s.rel = want - Math.Abs(g.minRel);
        return DisplayConfigSetDeviceInfo(ref s);
    }

    /// Restores, raises and puts the window's frame at x,y with its inside
    /// w x h (physical pixels); returns the frame { left, top, right, bottom }
    /// as DWM draws it (no drop shadow).
    public static int[] Place(IntPtr hwnd, int x, int y, int w, int h)
    {
        Aware();
        ShowWindow(hwnd, 9);
        RECT outer, client;
        GetWindowRect(hwnd, out outer); GetClientRect(hwnd, out client);
        int dw = (outer.Right - outer.Left) - client.Right, dh = (outer.Bottom - outer.Top) - client.Bottom;
        SetWindowPos(hwnd, IntPtr.Zero, x, y, w + dw, h + dh, 0x0040);
        SetForegroundWindow(hwnd);
        return Frame(hwnd);
    }

    public static int[] Frame(IntPtr hwnd)
    {
        Aware();
        RECT r;
        if (DwmGetWindowAttribute(hwnd, 9, out r, Marshal.SizeOf(typeof(RECT))) != 0) GetWindowRect(hwnd, out r);
        return new[] { r.Left, r.Top, r.Right, r.Bottom };
    }

    /// The inside of the window on the screen: { x, y, w, h }, and its DPI.
    public static int[] Client(IntPtr hwnd)
    {
        Aware();
        RECT c; GetClientRect(hwnd, out c);
        var p = new Point(0, 0); ClientToScreen(hwnd, ref p);
        return new[] { p.X, p.Y, c.Right, c.Bottom, (int)GetDpiForWindow(hwnd) };
    }

    public static void Move(int x, int y) { Aware(); SetCursorPos(x, y); }

    public static void Click(int x, int y)
    {
        Aware(); SetCursorPos(x, y);
        System.Threading.Thread.Sleep(80);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(40);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
    }

    /// Presses the keys together (modifiers first), then lets them go.
    public static void Keys(byte[] vks)
    {
        foreach (var vk in vks) { keybd_event(vk, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(30); }
        for (int i = vks.Length - 1; i >= 0; i--) { keybd_event(vks[i], 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(30); }
    }

    /// The share of pixels (0-1) that differ by more than 24 in a channel
    /// between two pictures, over their common top-left part: the log's
    /// proof that a scene's menu or dialog opened.
    public static double Changed(string a, string b)
    {
        using (var x = new Bitmap(a)) using (var y = new Bitmap(b))
        {
            int w = Math.Min(x.Width, y.Width), h = Math.Min(x.Height, y.Height), n = 0;
            var r = new Rectangle(0, 0, w, h);
            var dx = x.LockBits(r, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var dy = y.LockBits(r, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var px = new int[w * h]; var py = new int[w * h];
            for (int row = 0; row < h; row++)
            {
                Marshal.Copy(dx.Scan0 + row * dx.Stride, px, row * w, w);
                Marshal.Copy(dy.Scan0 + row * dy.Stride, py, row * w, w);
            }
            x.UnlockBits(dx); y.UnlockBits(dy);
            for (int i = 0; i < px.Length; i++)
            {
                int p = px[i], q = py[i];
                if (Math.Abs((p & 255) - (q & 255)) > 24 || Math.Abs(((p >> 8) & 255) - ((q >> 8) & 255)) > 24
                    || Math.Abs(((p >> 16) & 255) - ((q >> 16) & 255)) > 24) n++;
            }
            return w * h == 0 ? 0 : (double)n / (w * h);
        }
    }

    /// The screen from x,y, w x h, as a PNG: what the operator sees there,
    /// menus and dialogs over the window included.
    public static void Shot(int x, int y, int w, int h, string path)
    {
        Aware();
        // Only what is on the screen: a window taller than the screen (Qt's
        // minimum size at a high scale on a small display) is cut there.
        w = Math.Min(w, GetSystemMetrics(0) - x);
        h = Math.Min(h, GetSystemMetrics(1) - y);
        using (var bmp = new Bitmap(w, h, PixelFormat.Format24bppRgb))
        {
            using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
            bmp.Save(path, ImageFormat.Png);
        }
    }
}
