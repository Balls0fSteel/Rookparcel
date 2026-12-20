# RpUia: drive Win32 windows through Windows' own UI Automation (the native COM API),
# for Rookparcel's hand checks and any other dialog of it. Windows PowerShell 5.1, in the
# logged-on desktop session (over plain SSH there is no desktop: see README.md).
#
# Controls are found by their name (the text a user reads, compared without access-key '&',
# a trailing "..." or a tab and its shortcut) or by their automation id (a Win32 control's
# id). Buttons, check boxes and option buttons of Win32 dialogs are pressed with a posted
# BM_CLICK, which does not wait for a modal dialog it opens; everything else through UIA
# patterns on a worker thread, so a pattern call that opens a modal loop cannot hang the
# script.
Set-StrictMode -Version 2
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

# The .NET managed client (System.Windows.Automation) sees no Win32 control here: its
# client-side proxies do not load on this Windows (every control is a nameless Pane, and the
# menu bar is missing). Windows' native UI Automation (UIAutomationCore, the COM API) has
# its own proxies and sees them all, so the COM API is used. Its interop assembly is made
# once from the type library inside UIAutomationCore.dll, as tlbimp would, and cached.
$script:Cache = Join-Path $env:LOCALAPPDATA 'rp-gui-drive'
$script:Interop = Join-Path $script:Cache 'Interop.UIAutomationClient.dll'
if (-not ('RpEl' -as [type])) {
    if (-not (Test-Path $script:Interop)) {
        New-Item -ItemType Directory -Force $script:Cache | Out-Null
        Add-Type -TypeDefinition @'
using System; using System.Reflection; using System.Runtime.InteropServices;
public class RpTlbSink : ITypeLibImporterNotifySink {
    public void ReportEvent(ImporterEventKind k, int c, string m) { }
    public Assembly ResolveRef(object t) { return null; }
}
public static class RpTlb {
    [DllImport("oleaut32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void LoadTypeLibEx(string file, int kind, [MarshalAs(UnmanagedType.Interface)] out object lib);
    public static void Import(string dll, string dir, string name) {
        object lib;
        LoadTypeLibEx(dll, 0, out lib);
        var b = new TypeLibConverter().ConvertTypeLibToAssembly(lib, System.IO.Path.Combine(dir, name), 0, new RpTlbSink(), null, null, "UIAutomationClient", null);
        string cwd = Environment.CurrentDirectory;
        Environment.CurrentDirectory = dir;
        try { b.Save(name); } finally { Environment.CurrentDirectory = cwd; }
    }
}
'@
        [RpTlb]::Import("$env:windir\System32\UIAutomationCore.dll", $script:Cache, 'Interop.UIAutomationClient.dll')
    }
    # loaded first, so the type below finds it by name when it runs
    [Reflection.Assembly]::LoadFrom($script:Interop) | Out-Null
    Add-Type -ReferencedAssemblies $script:Interop, System.Drawing -TypeDefinition @'
using System;
using System.Text;
using System.Threading;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using UIA = UIAutomationClient;

/// One UI Automation element, with plain .NET members PowerShell can call (the COM
/// interfaces themselves have no IDispatch, so PowerShell cannot).
public class RpEl {
    internal UIA.IUIAutomationElement E;
    public RpEl(UIA.IUIAutomationElement e) { E = e; }
    public string Name { get { try { return E.CurrentName ?? ""; } catch { return ""; } } }
    public int ControlTypeId { get { try { return E.CurrentControlType; } catch { return 0; } } }
    public string ControlType { get { return RpUiaCore.TypeName(ControlTypeId); } }
    public string AutomationId { get { try { return E.CurrentAutomationId ?? ""; } catch { return ""; } } }
    public string ClassName { get { try { return E.CurrentClassName ?? ""; } catch { return ""; } } }
    public int ProcessId { get { try { return E.CurrentProcessId; } catch { return 0; } } }
    public IntPtr Handle { get { try { return E.CurrentNativeWindowHandle; } catch { return IntPtr.Zero; } } }
    public bool Focusable { get { try { return E.CurrentIsKeyboardFocusable != 0; } catch { return false; } } }
    public bool Password { get { try { return E.CurrentIsPassword != 0; } catch { return true; } } }
    public bool IsEnabled { get { try { return E.CurrentIsEnabled != 0; } catch { return false; } } }
    public bool IsOffscreen { get { try { return E.CurrentIsOffscreen != 0; } catch { return true; } } }
    public bool Alive { get { try { var x = E.CurrentProcessId; return x != 0; } catch { return false; } } }

    /// Children (descendants = false) or descendants matching what is given (empty or 0: any).
    public RpEl[] Find(bool descendants, string automationId, int controlType, string className) {
        var a = RpUiaCore.A;
        var conds = new List<UIA.IUIAutomationCondition>();
        if (!string.IsNullOrEmpty(automationId)) conds.Add(a.CreatePropertyCondition(30011, automationId));
        if (controlType != 0) conds.Add(a.CreatePropertyCondition(30003, controlType));
        if (!string.IsNullOrEmpty(className)) conds.Add(a.CreatePropertyCondition(30012, className));
        UIA.IUIAutomationCondition c;
        if (conds.Count == 0) c = a.CreateTrueCondition();
        else if (conds.Count == 1) c = conds[0];
        else c = a.CreateAndConditionFromArray(conds.ToArray());
        UIA.IUIAutomationElementArray found;
        try { found = E.FindAll(descendants ? UIA.TreeScope.TreeScope_Descendants : UIA.TreeScope.TreeScope_Children, c); }
        catch { return new RpEl[0]; }
        if (found == null) return new RpEl[0];
        var r = new RpEl[found.Length];
        for (int i = 0; i < r.Length; i++) r[i] = new RpEl(found.GetElement(i));
        return r;
    }

    object P(int id) { return E.GetCurrentPattern(id); }
    public bool Has(int pattern) { try { return P(pattern) != null; } catch { return false; } }
    public void Invoke() { ((UIA.IUIAutomationInvokePattern)P(10000)).Invoke(); }
    public void Expand() { ((UIA.IUIAutomationExpandCollapsePattern)P(10005)).Expand(); }
    public void Collapse() { ((UIA.IUIAutomationExpandCollapsePattern)P(10005)).Collapse(); }
    public void Select() { ((UIA.IUIAutomationSelectionItemPattern)P(10010)).Select(); }
    public void Toggle() { ((UIA.IUIAutomationTogglePattern)P(10015)).Toggle(); }
    public void DoDefaultAction() { ((UIA.IUIAutomationLegacyIAccessiblePattern)P(10018)).DoDefaultAction(); }
    public void Focus() { E.SetFocus(); }
    public void SetValue(string v) { ((UIA.IUIAutomationValuePattern)P(10002)).SetValue(v); }
    /// 0 off, 1 on, 2 indeterminate; -1 without the pattern.
    public int ToggleState { get { try { return (int)((UIA.IUIAutomationTogglePattern)P(10015)).CurrentToggleState; } catch { return -1; } } }
    public bool IsSelected { get { try { return ((UIA.IUIAutomationSelectionItemPattern)P(10010)).CurrentIsSelected != 0; } catch { return false; } } }
    /// 0 collapsed, 1 expanded, 2 partly, 3 leaf; -1 without the pattern.
    public int ExpandState { get { try { return (int)((UIA.IUIAutomationExpandCollapsePattern)P(10005)).CurrentExpandCollapseState; } catch { return -1; } } }
    public string Value { get { try { return ((UIA.IUIAutomationValuePattern)P(10002)).CurrentValue; } catch { return null; } } }
    public string LegacyValue { get { try { return ((UIA.IUIAutomationLegacyIAccessiblePattern)P(10018)).CurrentValue; } catch { return null; } } }
    public uint LegacyState { get { try { return ((UIA.IUIAutomationLegacyIAccessiblePattern)P(10018)).CurrentState; } catch { return 0; } } }
    public override string ToString() { return ControlType + " '" + Name + "' id=" + AutomationId + " class=" + ClassName; }
}

public static class RpUiaCore {
    public static UIA.IUIAutomation A = new UIA.CUIAutomation8();
    static readonly string[] Types = { "Button", "Calendar", "CheckBox", "ComboBox", "Edit", "Hyperlink", "Image",
        "ListItem", "List", "Menu", "MenuBar", "MenuItem", "ProgressBar", "RadioButton", "ScrollBar", "Slider",
        "Spinner", "StatusBar", "Tab", "TabItem", "Text", "ToolBar", "ToolTip", "Tree", "TreeItem", "Custom",
        "Group", "Thumb", "DataGrid", "DataItem", "Document", "SplitButton", "Window", "Pane", "Header",
        "HeaderItem", "Table", "TitleBar", "Separator", "SemanticZoom", "AppBar" };
    public static string TypeName(int id) { int i = id - 50000; return i >= 0 && i < Types.Length ? Types[i] : id.ToString(); }
    public static int TypeId(string name) { int i = Array.IndexOf(Types, name); if (i < 0) throw new ArgumentException("no control type " + name); return 50000 + i; }
    public static RpEl Root() { return new RpEl(A.GetRootElement()); }
    public static RpEl Focused() { return new RpEl(A.GetFocusedElement()); }
    public static RpEl FromHandle(IntPtr h) { return new RpEl(A.ElementFromHandle(h)); }

    /// A pattern call on a thread of its own: returns after waitMs at most (a call that opens a
    /// modal loop may not return until it ends). The error, or null.
    public static string Later(RpEl e, string what, string arg, int waitMs) {
        string error = null;
        bool done = false;
        var t = new Thread(delegate() {
            try {
                switch (what) {
                    case "invoke": e.Invoke(); break;
                    case "expand": e.Expand(); break;
                    case "collapse": e.Collapse(); break;
                    case "select": e.Select(); break;
                    case "toggle": e.Toggle(); break;
                    case "default": e.DoDefaultAction(); break;
                    case "value": e.SetValue(arg); break;
                    default: error = "unknown action " + what; break;
                }
            } catch (Exception x) { error = x.GetType().Name + ": " + x.Message; }
            done = true;
        });
        t.IsBackground = true;
        t.SetApartmentState(ApartmentState.MTA);
        t.Start();
        if (waitMs > 0) t.Join(waitMs);
        return done ? error : null;
    }
}

public static class RpNative {
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr wp, StringBuilder lp);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr wp, string lp);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr wp, IntPtr lp, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    public const uint BM_CLICK = 0x00F5, WM_SETTEXT = 0x000C, WM_GETTEXT = 0x000D, WM_GETTEXTLENGTH = 0x000E, WM_CLOSE = 0x0010;

    public static string ClassName(IntPtr h) {
        var s = new StringBuilder(256);
        GetClassNameW(h, s, s.Capacity);
        return s.ToString();
    }

    public static string Text(IntPtr h) {
        IntPtr n;
        if (SendMessageTimeoutW(h, WM_GETTEXTLENGTH, IntPtr.Zero, IntPtr.Zero, 2, 5000, out n) == IntPtr.Zero) return null;
        var s = new StringBuilder(n.ToInt32() + 2);
        SendMessageW(h, WM_GETTEXT, (IntPtr)s.Capacity, s);
        return s.ToString();
    }

    public static void SetText(IntPtr h, string text) { SendMessageW(h, WM_SETTEXT, IntPtr.Zero, text); }

    /// Brings h to the front, even from a process that is not in front (Windows refuses
    /// SetForegroundWindow then, unless input is attached to the window in front).
    public static bool Front(IntPtr h) {
        IntPtr fg = GetForegroundWindow();
        if (fg == h) return true;
        uint pid;
        uint other = GetWindowThreadProcessId(fg, out pid);
        uint me = GetCurrentThreadId();
        bool attached = other != 0 && other != me && AttachThreadInput(me, other, true);
        keybd_event(0x12, 0, 0, UIntPtr.Zero); keybd_event(0x12, 0, 2, UIntPtr.Zero);
        ShowWindow(h, 9);
        bool ok = SetForegroundWindow(h);
        if (attached) AttachThreadInput(me, other, false);
        return ok;
    }

    /// A screenshot of h's window (PrintWindow, so it works when covered) as a PNG.
    public static void Shot(IntPtr h, string path) {
        RECT r;
        GetWindowRect(h, out r);
        int w = Math.Max(1, r.Right - r.Left), ht = Math.Max(1, r.Bottom - r.Top);
        using (var bmp = new System.Drawing.Bitmap(w, ht)) {
            using (var g = System.Drawing.Graphics.FromImage(bmp)) {
                IntPtr dc = g.GetHdc();
                bool ok = PrintWindow(h, dc, 2);
                g.ReleaseHdc(dc);
                if (!ok) g.CopyFromScreen(r.Left, r.Top, 0, 0, new System.Drawing.Size(w, ht));
            }
            bmp.Save(path, System.Drawing.Imaging.ImageFormat.Png);
        }
    }
}
'@
}

# ---- Names

$script:Nul = [string][char]0  # stands in for '&&' while single '&' go
function ConvertTo-RpPlain([string]$Text) {
    <# A label as compared: no '&' access keys ('&&' stays one '&'), no tab and shortcut after
       it, no trailing '...' or ':', blanks trimmed. #>
    if ($null -eq $Text) { return '' }
    $t = $Text -replace "`t.*$", ''
    $t = $t.Replace('&&', $script:Nul).Replace('&', '').Replace($script:Nul, '&').Trim()
    $t = $t -replace '(\.\.\.|\u2026)$', ''
    return $t.Trim()
}

function Test-RpName([string]$Actual, [string]$Wanted, [switch]$Like) {
    $a = ConvertTo-RpPlain $Actual
    $w = ConvertTo-RpPlain $Wanted
    if ($Like) { return $a -like "*$w*" }
    return $a -eq $w
}

# ---- Waiting

function Wait-RpUntil([scriptblock]$Condition, [int]$TimeoutSec = 20, [int]$PollMs = 250, [string]$What = 'condition') {
    <# Polls $Condition until it returns something truthy (returned), or throws after the timeout. #>
    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSec)
    do {
        $r = & $Condition
        if ($r) { return $r }
        Start-Sleep -Milliseconds $PollMs
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out after $TimeoutSec s waiting for $What"
}

# ---- Windows

function Get-RpRoot { [RpUiaCore]::Root() }

function Get-RpTopWindows([int]$ProcessId = 0) {
    foreach ($w in (Get-RpRoot).Find($false, '', 0, '')) {
        if ($ProcessId -and $w.ProcessId -ne $ProcessId) { continue }
        $w
    }
}

function Get-RpWindows {
    <# Top-level windows and the dialogs UIA shows inside them (modal dialogs often are),
       filtered by -ProcessId, -ProcessName (all its processes), -ClassName and -Title (a
       wildcard on the plain name). #>
    param([string]$Title, [int]$ProcessId, [string]$ProcessName, [string]$ClassName)
    $pids = @()
    if ($ProcessName) {
        $pids = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | ForEach-Object Id)
        if (-not $pids) { return }
    }
    $winType = [RpUiaCore]::TypeId('Window')
    foreach ($top in (Get-RpTopWindows -ProcessId $ProcessId)) {
        if ($pids -and $pids -notcontains $top.ProcessId) { continue }
        # dialogs show inside their owner, and a dialog opened by a dialog inside that one
        $cands = @($top) + @($top.Find($true, '', $winType, ''))
        foreach ($w in $cands) {
            if ($ClassName -and $w.ClassName -ne $ClassName) { continue }
            if ($Title -and -not ((ConvertTo-RpPlain $w.Name) -like $Title)) { continue }
            $w
        }
    }
}

function Find-RpWindow {
    param([string]$Title, [int]$ProcessId, [string]$ProcessName, [string]$ClassName)
    Get-RpWindows @PSBoundParameters | Select-Object -First 1
}

function Wait-RpWindow {
    <# Find-RpWindow, waited for (default 20 s). #>
    param([string]$Title, [int]$ProcessId, [string]$ProcessName, [string]$ClassName, [int]$TimeoutSec = 20)
    $f = @{} + $PSBoundParameters
    $f.Remove('TimeoutSec') | Out-Null
    Wait-RpUntil -TimeoutSec $TimeoutSec -What "window '$Title'" -Condition { Find-RpWindow @f }
}

function Wait-RpWindowGone($Window, [int]$TimeoutSec = 20) {
    $h = $Window.Handle
    Wait-RpUntil -TimeoutSec $TimeoutSec -What "the window '$($Window.Name)' to close" -Condition { -not [RpNative]::IsWindow($h) } | Out-Null
}

function Set-RpFront($Window) { [RpNative]::Front($Window.Handle) | Out-Null }

# ---- Controls

function Find-RpControl {
    <# The first descendant of $Parent matching every filter: -Name (plain, exact unless -Like),
       -AutomationId, -ControlType ('Button', 'Edit', 'CheckBox', 'RadioButton', 'Text',
       'MenuItem', 'ComboBox', 'List', 'ListItem', 'DataItem', 'Tab', 'TabItem', ...), -ClassName;
       -All for every match, -Children for children only. Waits up to -TimeoutSec and throws;
       with -TimeoutSec 0 it looks once and gives $null. #>
    param([Parameter(Mandatory)]$Parent, [string]$Name, [string]$AutomationId, [string]$ControlType, [string]$ClassName,
          [switch]$Like, [switch]$All, [int]$TimeoutSec = 5, [switch]$Children)
    $type = if ($ControlType) { [RpUiaCore]::TypeId($ControlType) } else { 0 }
    $look = {
        $hits = @()
        foreach ($e in $Parent.Find(-not $Children, $AutomationId, $type, $ClassName)) {
            if ($Name -and -not (Test-RpName $e.Name $Name -Like:$Like)) { continue }
            if (-not $All) { return , $e }
            $hits += $e
        }
        if ($All -and $hits.Count) { return , $hits }
        $null
    }
    if ($TimeoutSec -le 0) { return (& $look) }
    $what = "control name='$Name' id='$AutomationId' type='$ControlType' in '$($Parent.Name)'"
    Wait-RpUntil -TimeoutSec $TimeoutSec -What $what -Condition $look
}

function Invoke-RpControl {
    <# Presses a button (or invokes any control): a Win32 button gets a posted BM_CLICK, which does
       not wait for what it opens; anything else UIA's Invoke on a worker thread. #>
    param([Parameter(Mandatory)]$Element)
    $h = $Element.Handle
    if ($h -ne [IntPtr]::Zero -and [RpNative]::ClassName($h) -eq 'Button') {
        [RpNative]::PostMessageW($h, [RpNative]::BM_CLICK, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        return
    }
    $how = if ($Element.Has(10000)) { 'invoke' } else { 'default' }
    $err = [RpUiaCore]::Later($Element, $how, $null, 500)
    if ($err) { throw "Invoke failed on $Element : $err" }
}

function Push-RpButton {
    <# Presses the button named -Name (or with -AutomationId) in $Window, once it is enabled. #>
    param([Parameter(Mandatory)]$Window, [string]$Name, [string]$AutomationId, [int]$TimeoutSec = 5)
    $b = Find-RpControl -Parent $Window -Name $Name -AutomationId $AutomationId -ControlType Button -TimeoutSec $TimeoutSec
    Wait-RpUntil -TimeoutSec $TimeoutSec -What "button '$Name$AutomationId' enabled" -Condition { $b.IsEnabled } | Out-Null
    Invoke-RpControl $b
}

function Set-RpCheck {
    <# Ticks (or with -Off clears) a check box, clicking it as a user would. #>
    param([Parameter(Mandatory)]$Element, [switch]$Off)
    $want = if ($Off) { 0 } else { 1 }
    if ($Element.ToggleState -ne $want) {
        Invoke-RpControl $Element
        Wait-RpUntil -TimeoutSec 5 -What 'the check box to change' -Condition { $Element.ToggleState -eq $want } | Out-Null
    }
}

function Select-RpOption {
    <# Picks an option button (radio), a list item or a tab. #>
    param([Parameter(Mandatory)]$Element)
    $h = $Element.Handle
    if ($h -ne [IntPtr]::Zero -and [RpNative]::ClassName($h) -eq 'Button') {
        [RpNative]::PostMessageW($h, [RpNative]::BM_CLICK, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        Wait-RpUntil -TimeoutSec 5 -What 'the option to be picked' -Condition { $Element.IsSelected -or $Element.ToggleState -eq 1 } | Out-Null
        return
    }
    $err = [RpUiaCore]::Later($Element, 'select', $null, 3000)
    if ($err) { throw "Select failed on $Element : $err" }
}

function Set-RpText {
    <# Sets an edit box's text (WM_SETTEXT on a Win32 edit, else UIA's Value pattern). #>
    param([Parameter(Mandatory)]$Element, [Parameter(Mandatory)][AllowEmptyString()][string]$Text)
    $h = $Element.Handle
    if ($h -ne [IntPtr]::Zero -and [RpNative]::ClassName($h) -eq 'Edit') { [RpNative]::SetText($h, $Text); return }
    $err = [RpUiaCore]::Later($Element, 'value', $Text, 5000)
    if ($err) { throw "SetValue failed on $Element : $err" }
}

function Get-RpText {
    <# What a control shows: an edit's whole text (also a read-only multi-line one), else its name. #>
    param([Parameter(Mandatory)]$Element)
    $h = $Element.Handle
    if ($h -ne [IntPtr]::Zero -and [RpNative]::ClassName($h) -eq 'Edit') { return [RpNative]::Text($h) }  # also a Document (multi-line)
    $v = $Element.Value
    if ($v) { return $v }
    $Element.Name
}

function Get-RpAllText {
    <# Every text, edit, option and button name in $Window, in tree order: for reading a page. #>
    param([Parameter(Mandatory)]$Window)
    $out = @()
    foreach ($e in $Window.Find($true, '', 0, '')) {
        if ($e.ControlType -in 'TitleBar', 'MenuBar', 'ScrollBar', 'Thumb') { continue }
        $t = Get-RpText $e
        if ($t) { $out += $t }
    }
    $out -join "`n"
}

function Select-RpComboItem {
    <# Picks item $Index (or the item named -Name) of a drop-down list. #>
    param([Parameter(Mandatory)]$Element, [int]$Index = -1, [string]$Name)
    $Element.Expand()
    Start-Sleep -Milliseconds 300
    $items = @(Find-RpControl -Parent $Element -ControlType ListItem -All -TimeoutSec 3)
    $pick = if ($Name) { $items | Where-Object { Test-RpName $_.Name $Name } | Select-Object -First 1 } else { $items[$Index] }
    if (-not $pick) { throw "No item '$Name$Index' in $Element" }
    $err = [RpUiaCore]::Later($pick, 'select', $null, 3000)
    try { $Element.Collapse() } catch { }
    if ($err) { throw "Combo select failed: $err" }
}

# ---- Menus

function Get-RpPopupMenus([int]$ProcessId) {
    <# The popup menus open now (class #32768): top-level ones, and the ones UIA shows inside the
       window that owns them (Win32 menus show there). #>
    $menuType = [RpUiaCore]::TypeId('Menu')
    $all = @((Get-RpRoot).Find($false, '', $menuType, '#32768'))
    foreach ($top in (Get-RpTopWindows -ProcessId $ProcessId)) { $all += @($top.Find($true, '', $menuType, '#32768')) }
    @($all | Where-Object { $_ -and (-not $ProcessId -or $_.ProcessId -eq $ProcessId) })
}

function Open-RpMenu {
    <# Opens the menu bar item and the submenus of $Path in $Window (e.g. 'File','Export/Import')
       and returns the last popup menu, left open. #>
    param([Parameter(Mandatory)]$Window, [Parameter(Mandatory)][string[]]$Path)
    Set-RpFront $Window
    $bars = @(Find-RpControl -Parent $Window -ControlType MenuBar -All -TimeoutSec 5)
    $bar = $bars | Where-Object { $_.Name -ne 'System' -and $_.AutomationId -ne 'SystemMenuBar' } | Select-Object -First 1
    if (-not $bar) { throw "No menu bar in '$($Window.Name)'" }
    $item = Find-RpControl -Parent $bar -Name $Path[0] -ControlType MenuItem -Children
    $menu = $null
    for ($i = 0; $i -lt $Path.Count; $i++) {
        if ($i -gt 0) { $item = Find-RpControl -Parent $menu -Name $Path[$i] -ControlType MenuItem }
        $before = @(Get-RpPopupMenus $Window.ProcessId).Count
        $err = [RpUiaCore]::Later($item, 'expand', $null, 3000)
        if ($err) { $err = [RpUiaCore]::Later($item, 'default', $null, 3000) }
        if ($err) { throw "Opening '$($Path[$i])' failed: $err" }
        $name = $Path[$i]
        $menu = Wait-RpUntil -TimeoutSec 5 -What "the '$name' menu" -Condition {
            $open = @(Get-RpPopupMenus $Window.ProcessId)
            $named = @($open | Where-Object { Test-RpName $_.Name $name })
            if ($named) { return $named[-1] }
            if ($open.Count -gt $before) { return $open[-1] }
            # some menus show as the item's child
            $kid = Find-RpControl -Parent $item -ControlType Menu -Children -TimeoutSec 0
            if ($kid) { return $kid }
            $null
        }
    }
    $menu
}

function Get-RpMenuItems {
    <# The items of a popup menu, in order: Name (plain), Enabled, Separator. #>
    param([Parameter(Mandatory)]$Menu)
    foreach ($e in $Menu.Find($false, '', 0, '')) {
        [pscustomobject]@{ Name = (ConvertTo-RpPlain $e.Name); Enabled = $e.IsEnabled; Separator = ($e.ControlType -eq 'Separator') }
    }
}

function Close-RpMenus($Window) {
    <# Closes the open menus (Escape until none is left). #>
    for ($i = 0; $i -lt 5; $i++) {
        if (-not (Get-RpPopupMenus $Window.ProcessId)) { break }
        Set-RpFront $Window
        [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
        Start-Sleep -Milliseconds 200
    }
    if (Get-RpPopupMenus $Window.ProcessId) { [System.Windows.Forms.SendKeys]::SendWait('%') }
}

function Invoke-RpMenu {
    <# Picks the menu item at the end of $Path, e.g. 'File','Export/Import','Export Backup...'.
       Returns at once; what it opens is waited for by the caller. Throws on a greyed item. #>
    param([Parameter(Mandatory)]$Window, [Parameter(Mandatory)][string[]]$Path)
    $menu = Open-RpMenu $Window $Path[0..($Path.Count - 2)]
    $item = Find-RpControl -Parent $menu -Name $Path[-1] -ControlType MenuItem
    if (-not $item.IsEnabled) { Close-RpMenus $Window; throw "Menu item '$($Path -join ' > ')' is greyed" }
    $how = if ($item.Has(10000)) { 'invoke' } else { 'default' }
    $err = [RpUiaCore]::Later($item, $how, $null, 500)
    if ($err) { throw "Picking '$($Path -join ' > ')' failed: $err" }
}

# ---- Message boxes and file dialogs

function Get-RpMessageBoxes([int]$ProcessId, [string]$Title) {
    foreach ($w in (Get-RpWindows -ProcessId $ProcessId -ClassName '#32770' -Title $Title)) {
        $text = @(Find-RpControl -Parent $w -AutomationId '65535' -ControlType Text -All -TimeoutSec 0)
        if (-not $text -or -not $text[0]) { continue }
        # a message box's buttons are IDOK..IDCONTINUE (1-11); a dialog with others is not one
        # (its static texts may have the id 65535 too)
        $all = @(Find-RpControl -Parent $w -ControlType Button -All -TimeoutSec 0 | Where-Object { $_ -and $_.AutomationId -notin 'Close', 'Minimize', 'Maximize' })
        if ($all | Where-Object { $_.AutomationId -notmatch '^([1-9]|1[01])$' }) { continue }
        $buttons = @($all | ForEach-Object { ConvertTo-RpPlain $_.Name })
        [pscustomobject]@{ Element = $w; Text = (($text | ForEach-Object { $_.Name }) -join "`n"); Buttons = $buttons; Title = $w.Name }
    }
}

function Wait-RpMessageBox {
    <# A message box of the process (a #32770 dialog with a text and buttons): Element, Text,
       Buttons, Title. -Contains: only one whose text has it. #>
    param([int]$ProcessId, [string]$Title, [int]$TimeoutSec = 20, [string]$Contains)
    Wait-RpUntil -TimeoutSec $TimeoutSec -What "a message box '$Contains'" -Condition {
        Get-RpMessageBoxes $ProcessId $Title | Where-Object { -not $Contains -or $_.Text -like "*$Contains*" } | Select-Object -First 1
    }
}

function Close-RpMessageBox {
    <# Answers a message box from Wait-RpMessageBox with the button named $Button (OK, Yes, No...). #>
    param([Parameter(Mandatory)]$Box, [string]$Button = 'OK')
    Push-RpButton -Window $Box.Element -Name $Button
    Wait-RpWindowGone $Box.Element 10
}

function Complete-RpFileDialog {
    <# Types $Path into the file dialog titled $Title (Open, Save As, ...) of the process and
       presses its Open/Save button; says Yes to "replace it?" with -Overwrite. #>
    param([int]$ProcessId, [Parameter(Mandatory)][string]$Title, [Parameter(Mandatory)][string]$Path, [switch]$Overwrite, [int]$TimeoutSec = 20)
    $dlg = Wait-RpWindow -ProcessId $ProcessId -Title $Title -TimeoutSec $TimeoutSec
    $edit = Wait-RpUntil -TimeoutSec 10 -What 'the file name box' -Condition {
        foreach ($id in '1148', '1001') {
            foreach ($c in @(Find-RpControl -Parent $dlg -AutomationId $id -TimeoutSec 0 -All)) {
                if (-not $c) { continue }
                if ($c.ControlType -eq 'Edit') { return $c }
                $e = Find-RpControl -Parent $c -ControlType Edit -TimeoutSec 0
                if ($e) { return $e }
            }
        }
        $null
    }
    # the Explorer-style dialog goes by what is typed: neither WM_SETTEXT nor UIA's Value pattern
    # changes the name it saves to, so the path is typed into the focused box
    Set-RpFront $dlg
    $edit.Focus()
    Start-Sleep -Milliseconds 200
    [System.Windows.Forms.SendKeys]::SendWait('^a{DEL}')
    [System.Windows.Forms.SendKeys]::SendWait(($Path -replace '([+^%~(){}\[\]])', '{$1}'))
    Start-Sleep -Milliseconds 200
    if ($edit.Value -ne $Path) { throw "The file name box says '$($edit.Value)', not '$Path'" }
    Start-Sleep -Milliseconds 300
    $ok = Find-RpControl -Parent $dlg -AutomationId '1' -ControlType Button
    Invoke-RpControl $ok
    if ($Overwrite) {
        try { Close-RpMessageBox (Wait-RpMessageBox -ProcessId $ProcessId -TimeoutSec 2 -Contains 'already exists') 'Yes' } catch { }
    }
    Wait-RpWindowGone $dlg 15
}

# ---- List views

function Get-RpListRows {
    <# The rows of a list view (SysListView32, owner-data ones too) as arrays of cell texts; with
       -Headers, objects keyed by the column headings. Only the rows UIA exposes (for a long
       owner-data list, the ones scrolled into view). #>
    param([Parameter(Mandatory)]$List, [switch]$Headers)
    $heads = @()
    if ($Headers) { $heads = @(Find-RpControl -Parent $List -ControlType HeaderItem -All -TimeoutSec 0 | Where-Object { $_ } | ForEach-Object { $_.Name }) }
    $dataItem = [RpUiaCore]::TypeId('DataItem'); $listItem = [RpUiaCore]::TypeId('ListItem')
    $rows = @($List.Find($false, '', $dataItem, '')) + @($List.Find($false, '', $listItem, ''))
    foreach ($row in $rows) {
        $sub = @($row.Find($false, '', 0, '') | Where-Object { $_.ControlType -in 'Text', 'Edit' })
        $cells = if ($sub.Count) { @($sub | ForEach-Object { Get-RpText $_ }) } else { @($row.Name) }
        if ($Headers -and $heads.Count) {
            $o = [ordered]@{}
            for ($i = 0; $i -lt $cells.Count; $i++) { $k = if ($i -lt $heads.Count -and $heads[$i]) { $heads[$i] } else { "col$i" }; $o[$k] = $cells[$i] }
            [pscustomobject]$o
        } else { , $cells }
    }
}

# ---- Clipboard and screenshots

function Get-RpClipboard { Get-Clipboard -Raw }

function Set-RpClipboard([string]$Text) { Set-Clipboard -Value $Text }

function Save-RpScreenshot {
    <# A PNG of $Window (or of the whole screen without one) at $Path. #>
    param($Window, [Parameter(Mandatory)][string]$Path)
    if ($Window) { [RpNative]::Shot($Window.Handle, $Path); return }
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function Get-RpAccessibility {
    <# List focusable controls and flag empty names. Use only with a disposable test
       profile. Include drawn controls even if a provider fails to report focusability. #>
    param([Parameter(Mandatory)]$Window)
    foreach ($e in $Window.Find($true, '', 0, '')) {
        $focusable = $e.Focusable
        if (!$focusable -and $e.ClassName -notin @('RookparcelGeneralField','RookparcelSchedGrid','RookparcelPanel','RookparcelCapChart')) { continue }
        $value = if ($e.Password) { '[protected]' } else {
            $v = $e.Value
            if ($null -eq $v) { $e.LegacyValue } else { $v }
        }
        $name = $e.Name
        [pscustomobject]@{
            Role = $e.ControlType
            Name = $name
            Value = $value
            MissingName = [string]::IsNullOrWhiteSpace($name)
            Focusable = $focusable
            Class = $e.ClassName
            Id = $e.AutomationId
        }
    }
}

function Show-RpTree {
    <# $Element's subtree (type, name, automation id, class), for finding a control by hand. #>
    param([Parameter(Mandatory)]$Element, [int]$Depth = 4, [string]$Indent = '')
    '{0}{1}{2}' -f $Indent, $Element, $(if ($Element.IsEnabled) { '' } else { ' (greyed)' })
    if ($Depth -le 0) { return }
    foreach ($k in $Element.Find($false, '', 0, '')) { Show-RpTree -Element $k -Depth ($Depth - 1) -Indent ($Indent + '  ') }
}

# ---- Results

$script:Results = New-Object System.Collections.ArrayList
function Write-RpResult {
    <# One result line, "PASS <check>: <detail>" or "FAIL ...", kept for Get-RpSummary. #>
    param([Parameter(Mandatory)][string]$Check, [Parameter(Mandatory)][bool]$Ok, [string]$Detail = '')
    $line = '{0} {1}: {2}' -f $(if ($Ok) { 'PASS' } else { 'FAIL' }), $Check, $Detail
    [void]$script:Results.Add($line)
    Write-Host $line
}
function Get-RpSummary { $script:Results }
function Get-RpFailed { @($script:Results | Where-Object { $_ -like 'FAIL *' }).Count }

Export-ModuleMember -Function *-Rp*
