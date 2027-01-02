using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

internal sealed class Usage
{
    internal int Five = -1, Week = -1;
    internal string FiveReset = "--", WeekReset = "--", Updated = "--";
    internal bool Fresh;
    internal static Usage Read()
    {
        var u = new Usage();
        try {
            var path = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), @"WinRust\mods\settings\chatgpt-usage.ini");
            var d = new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
            foreach (var line in File.ReadAllLines(path)) {
                int i = line.IndexOf('=');
                if (i > 0) d[line.Substring(0,i).Trim()] = line.Substring(i+1).Trim();
            }
            DateTime expires;
            u.Fresh = DateTime.TryParseExact(Get(d,"until"), "yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture, DateTimeStyles.None, out expires) && expires > DateTime.Now;
            if (!u.Fresh) return u;
            u.Five = Percent(d,"five"); u.Week = Percent(d,"week");
            u.Fresh = u.Five >= 0 || u.Week >= 0;
            u.FiveReset = Time(Get(d,"five_reset")); u.WeekReset = Time(Get(d,"week_reset"));
            u.Updated = Time(Get(d,"updated"));
        } catch (IOException) {} catch (UnauthorizedAccessException) {}
        return u;
    }
    static string Get(Dictionary<string,string> d,string key) { string v; return d.TryGetValue(key,out v) ? v : ""; }
    static int Percent(Dictionary<string,string> d,string key) { int n; return int.TryParse(Get(d,key),out n) && n>=0 && n<=100 ? n : -1; }
    static string Time(string s) { DateTime t; return DateTime.TryParse(s,CultureInfo.InvariantCulture,DateTimeStyles.None,out t) ? t.ToString("dd.MM HH:mm") : "--"; }
}
internal sealed class UsageWindow : Form
{
    static readonly Color Ink=Color.FromArgb(242,243,250), Muted=Color.FromArgb(173,171,190), Mint=Color.FromArgb(136,220,192), Violet=Color.FromArgb(192,174,255);
    const int WidthBase=202, HeightBase=40;
    static readonly IntPtr TOPMOST = new IntPtr(-1);
    const uint NOACTIVATE=0x0010, SHOWWINDOW=0x0040;
    readonly System.Windows.Forms.Timer timer=new System.Windows.Forms.Timer();
    Usage data=Usage.Read();
    Color background=Color.FromArgb(36,33,46);
    Rectangle barRect=Rectangle.Empty, slot=Rectangle.Empty;
    bool popupWanted=false, dragging=false,moved=false, previewMode=false;
    Point begin, origin;
    int? manualX=null;
    DateTime lastRead=DateTime.MinValue;
    float scale=1;
    readonly DetailWindow details;
    readonly ContextMenuStrip menu;
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls,string title);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out RECT r);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h,uint command);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr insert,int x,int y,int cx,int cy,uint flags);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,System.Text.StringBuilder cls,int count);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h,int index);
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left,Top,Right,Bottom; public Rectangle Bounds(){return Rectangle.FromLTRB(Left,Top,Right,Bottom);} }
    protected override bool ShowWithoutActivation { get {return true;} }
    protected override CreateParams CreateParams {get{var p=base.CreateParams;p.ExStyle|=0x08000000|0x80;return p;}}
    public UsageWindow()
    {
        Text="ChatGPT Usage";FormBorderStyle=FormBorderStyle.None;ShowInTaskbar=false;TopMost=true;
        StartPosition=FormStartPosition.Manual;DoubleBuffered=true;BackColor=background;
        SetStyle(ControlStyles.ResizeRedraw|ControlStyles.AllPaintingInWmPaint|ControlStyles.UserPaint,true);
        Size=new Size(WidthBase,HeightBase);Location=new Point(-10000,-10000);
        details=new DetailWindow();
        menu=new ContextMenuStrip();
        menu.Items.Add("Лимиты и время сброса",null,delegate{Toggle();});
        menu.Items.Add("Автоматическое размещение",null,delegate{manualX=null;Reposition();});
        menu.Items.Add("Закрыть виджет",null,delegate{Close();});
        ContextMenuStrip=menu;
        timer.Interval=1000;timer.Tick+=delegate{Tick();};timer.Start();
        Shown+=delegate{Tick();};
    }
    int S(int x){return Math.Max(1,(int)Math.Round(x*scale));}
    static bool Fullscreen(Screen screen)
    {
        IntPtr fg=GetForegroundWindow();RECT r;
        if(fg==IntPtr.Zero||fg==GetShellWindow()||!GetWindowRect(fg,out r))return false;
        var cls=new System.Text.StringBuilder(256);GetClassName(fg,cls,cls.Capacity);
        string c=cls.ToString();
        if(c=="Progman"||c=="WorkerW"||c=="topbar"||c=="topbar_second"||c=="Shell_TrayWnd")return false;
        var b=screen.Bounds;
        int style=GetWindowLongW(fg,-16);
        return (style&0x00C00000)==0 && (style&0x00040000)==0 && r.Left<=b.Left&&r.Top<=b.Top&&r.Right>=b.Right&&r.Bottom>=b.Bottom;
    }
    void Tick()
    {
        if(previewMode)return;
        if((DateTime.Now-lastRead).TotalSeconds>3){data=Usage.Read();lastRead=DateTime.Now;Invalidate();if(details.Visible)details.RefreshData(data);}
        Reposition();
    }
    void HideBoth(){if(details.Visible)details.Hide();if(Visible)Hide();}
    static int Tone(byte[] px,int stride,int x,int y){int i=y*stride+x*4;return (px[i]*29+px[i+1]*150+px[i+2]*77)>>8;}
    // Only the visible taskbar strip is sampled, never the rest of the desktop.
    // Pixel buffers are used to find free columns and then immediately discarded.
    static bool[] Occupied(Bitmap bmp,Rectangle skip,Rectangle bar)
    {
        int w=bmp.Width,h=bmp.Height;
        var data=bmp.LockBits(new Rectangle(0,0,w,h),System.Drawing.Imaging.ImageLockMode.ReadOnly,System.Drawing.Imaging.PixelFormat.Format32bppArgb);
        byte[] px=new byte[Math.Abs(data.Stride)*h];Marshal.Copy(data.Scan0,px,0,px.Length);bmp.UnlockBits(data);
        int stride=Math.Abs(data.Stride), inset=Math.Max(2,h/6);
        int[] row=new int[h];int[] histogram=new int[256];
        for(int y=inset;y<h-inset;y++){
            Array.Clear(histogram,0,histogram.Length);
            for(int x=0;x<w;x++)histogram[Tone(px,stride,x,y)]++;
            int n=0,v=0;while(v<255 && n+histogram[v]<=w/2){n+=histogram[v];v++;}row[y]=v;
        }
        var used=new bool[w];
        for(int x=0;x<w;x++){
            int sx=x+bar.Left;if(!skip.IsEmpty&&sx>=skip.Left&&sx<skip.Right)continue;
            int lo=255,hi=0,far=0;
            for(int y=inset;y<h-inset;y++){int v=Tone(px,stride,x,y);lo=Math.Min(lo,v);hi=Math.Max(hi,v);if(Math.Abs(v-row[y])>27)far++;}
            used[x]=hi-lo>28&&far>h/12;
        }
        // Keep meaningful icon clusters, ignore a stray background pixel.
        for(int x=0;x<w;){if(!used[x]){x++;continue;}int start=x,last=x,count=0,i=x;
            while(i<w&&i-last<=8){if(used[i]){last=i;count++;}i++;}
            if(count<Math.Max(2,h/9))for(int j=start;j<=last;j++)used[j]=false;
            x=last+1;
        }
        return used;
    }
    static void Block(bool[] a,int l,int r,int pad)
    {for(int i=Math.Max(0,l-pad);i<Math.Min(a.Length,r+pad);i++)a[i]=true;}
    static Rectangle SpotifyRect(Rectangle bar)
    {
        IntPtr h=FindWindowW("ViewBarSpotify",null);RECT r;
        if(h!=IntPtr.Zero&&IsWindowVisible(h)&&GetWindowRect(h,out r)){var rr=r.Bounds();if(rr.IntersectsWith(bar))return rr;}
        return Rectangle.Empty;
    }
    static int Choose(bool[] used,int width,int? desired)
    {
        int best=-1,score=int.MaxValue;
        for(int x=0;x+width<=used.Length;){
            if(used[x]){x++;continue;}
            int e=x;while(e<used.Length&&!used[e])e++;
            if(e-x>=width){
                int pick=desired.HasValue?Math.Max(x,Math.Min(desired.Value,e-width)):e-width;
                int dist=desired.HasValue?Math.Abs(pick-desired.Value):used.Length-pick;
                if(dist<score){score=dist;best=pick;}
            }x=Math.Max(x+1,e);
        }
        return best;
    }
    void Reposition()
    {
        IntPtr bar=FindWindowW("topbar",null);RECT r;
        if(bar==IntPtr.Zero||!IsWindowVisible(bar)||!GetWindowRect(bar,out r)){HideBoth();return;}
        Rectangle b=r.Bounds();Screen screen=Screen.FromHandle(bar);Rectangle bounds=screen.Bounds;
        if(b.Width<b.Height*3||b.Height<26||b.Height>180||b.Width>bounds.Width+4||b.Top<bounds.Top-2||b.Bottom>bounds.Bottom+2||Fullscreen(screen)){HideBoth();return;}
        float nextScale=Math.Min(2f,Math.Max(.70f,(b.Height-4f)/HeightBase));scale=nextScale;
        int w=S(WidthBase),h=S(HeightBase),pad=S(8);
        if(b.Width<w+2*pad){HideBoth();return;}
        try{
            using(var bmp=new Bitmap(b.Width,b.Height,System.Drawing.Imaging.PixelFormat.Format32bppArgb)){
                using(var g=Graphics.FromImage(bmp))g.CopyFromScreen(b.Location,Point.Empty,b.Size);
                Rectangle skip=Visible&&slot.IntersectsWith(b)?slot:Rectangle.Empty;
                bool[] used=Occupied(bmp,skip,b), padded=new bool[used.Length];
                for(int i=0;i<used.Length;i++)if(used[i])Block(padded,i,i+1,pad);
                var spotify=SpotifyRect(b);if(!spotify.IsEmpty)Block(padded,spotify.Left-b.Left,spotify.Right-b.Left,pad);
                Block(padded,0,pad,0);Block(padded,b.Width-pad,b.Width,0);
                // For a full-width taskbar, prefer the gap between centered apps and the tray.
                bool[] right=(bool[])padded.Clone();
                if(b.Width>screen.Bounds.Width*.9){
                    // Reserve the entire notification area, including thin arrows that pixel scanning may miss.
                    Block(padded,b.Width-S(346),b.Width,0);
                    right=(bool[])padded.Clone();for(int i=0;i<right.Length/2;i++)right[i]=true;
                }
                int? wanted=manualX.HasValue?(int?)(manualX.Value-b.Left):null;
                int x=Choose(wanted.HasValue?padded:right,w,wanted);
                if(x<0)x=Choose(padded,w,wanted);
                if(x<0){HideBoth();return;}
                int yy=(b.Height-h)/2;
                // Sample beside the proposed pill, excluding its own previous rectangle.
                int sx=Math.Max(0,Math.Min(b.Width-1,x-3));
                if(!skip.IsEmpty&&skip.Contains(sx+b.Left,b.Top+b.Height/2))sx=Math.Max(0,Math.Min(b.Width-1,x+w+3));
                if(skip.IsEmpty||!skip.Contains(sx+b.Left,b.Top+b.Height/2))background=bmp.GetPixel(sx,b.Height/2);
                slot=new Rectangle(b.Left+x,b.Top+yy,w,h);barRect=b;
                if(!Visible)Show();
                if(Bounds!=slot)SetWindowPos(Handle,TOPMOST,slot.X,slot.Y,slot.Width,slot.Height,NOACTIVATE|SHOWWINDOW);
                // Don't reorder above other menus unless the taskbar overtakes this window.
                for(IntPtr above=GetWindow(Handle,3);above!=IntPtr.Zero;above=GetWindow(above,3)){if(above==bar){SetWindowPos(Handle,TOPMOST,slot.X,slot.Y,slot.Width,slot.Height,NOACTIVATE|SHOWWINDOW);break;}}
                if(popupWanted){details.Place(slot,b,screen.Bounds,data);if(!details.Visible)details.Show();}
                Invalidate();
            }
        }catch(ExternalException){HideBoth();}catch(ArgumentException){HideBoth();}
    }
    void Toggle(){popupWanted=!popupWanted;if(!popupWanted)details.Hide();else if(!slot.IsEmpty){details.Place(slot,barRect,Screen.FromRectangle(slot).Bounds,data);details.Show();}}
    protected override void OnMouseDown(MouseEventArgs e){base.OnMouseDown(e);if(e.Button==MouseButtons.Left){dragging=true;moved=false;begin=Cursor.Position;origin=Location;Capture=true;}}
    protected override void OnMouseMove(MouseEventArgs e){base.OnMouseMove(e);if(!dragging)return;Point now=Cursor.Position;if(Math.Abs(now.X-begin.X)>5)moved=true;if(moved){manualX=origin.X+now.X-begin.X;Reposition();}}
    protected override void OnMouseUp(MouseEventArgs e){base.OnMouseUp(e);if(e.Button!=MouseButtons.Left||!dragging)return;dragging=false;Capture=false;if(!moved)Toggle();}
    internal static void Label(Graphics g,string value,float x,float y,float size,Color color,FontStyle style){using(var f=new Font("Segoe UI",size,style,GraphicsUnit.Pixel))using(var b=new SolidBrush(color))g.DrawString(value,f,b,new PointF(x,y));}
    static Color Contrast(Color bg){return (bg.R*77+bg.G*150+bg.B*29)/256>168?Color.FromArgb(32,34,41):Ink;}
    void Ring(Graphics g,int percent,int x,Color color,Color ink)
    {
        Rectangle r=new Rectangle(x,6,28,28);
        using(var tr=new Pen(Color.FromArgb(100,Muted),2.5f))g.DrawEllipse(tr,r);
        if(data.Fresh&&percent>=0)using(var pen=new Pen(percent<=15?Color.FromArgb(245,103,116):color,2.5f)){pen.StartCap=LineCap.Round;pen.EndCap=LineCap.Round;g.DrawArc(pen,r,-90,percent*3.6f);}
        using(var f=new Font("Segoe UI",9f,FontStyle.Bold,GraphicsUnit.Pixel))using(var b=new SolidBrush(ink))
        using(var sf=new StringFormat(){Alignment=StringAlignment.Center,LineAlignment=StringAlignment.Center})g.DrawString(data.Fresh&&percent>=0?percent+"%":"--",f,b,r,sf);
    }
    protected override void OnPaint(PaintEventArgs e){base.OnPaint(e);PaintBar(e.Graphics);}
    void PaintBar(Graphics g)
    {
        g.Clear(background);g.SmoothingMode=SmoothingMode.AntiAlias;g.TextRenderingHint=System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;g.ScaleTransform(scale,scale);
        Color ink=Contrast(background), muted=ink==Ink?Muted:Color.FromArgb(86,87,94);
        using(var b=new SolidBrush(data.Fresh?Mint:muted))g.FillEllipse(b,3,17,5,5);
        Label(g,"ChatGPT",12,5,11,ink,FontStyle.Bold);Label(g,"осталось",12,20,10,muted,FontStyle.Regular);
        Ring(g,data.Five,73,Mint,ink);Label(g,"5ч",105,13,11,muted,FontStyle.Regular);
        Ring(g,data.Week,132,Violet,ink);Label(g,"7д",164,13,11,muted,FontStyle.Regular);
        using(var p=new Pen(muted,1.2f))g.DrawLines(p,new[]{new Point(188,17),new Point(192,21),new Point(196,17)});
    }
    public void Preview(string path){previewMode=true;data=new Usage{Fresh=true,Five=63,Week=88,FiveReset="01.01 10:00",WeekReset="07.01 10:00",Updated="01.01 09:00"};scale=1;using(var b=new Bitmap(WidthBase,HeightBase)){using(var g=Graphics.FromImage(b))PaintBar(g);b.Save(path,System.Drawing.Imaging.ImageFormat.Png);}}
    protected override void Dispose(bool disposing){if(disposing){timer.Dispose();menu.Dispose();details.Dispose();}base.Dispose(disposing);}
    sealed class DetailWindow:Form
    {
        Usage data;
        public DetailWindow(){Text="ChatGPT Usage Details";FormBorderStyle=FormBorderStyle.None;ShowInTaskbar=false;TopMost=true;StartPosition=FormStartPosition.Manual;BackColor=Color.FromArgb(27,29,39);DoubleBuffered=true;Size=new Size(272,140);data=Usage.Read();}
        protected override bool ShowWithoutActivation{get{return true;}}
        protected override CreateParams CreateParams{get{var p=base.CreateParams;p.ExStyle|=0x08000000|0x80;return p;}}
        public void RefreshData(Usage u){data=u;Invalidate();}
        public void Place(Rectangle s,Rectangle bar,Rectangle screen,Usage u){data=u;int x=Math.Max(screen.Left,Math.Min(s.Right-Width,screen.Right-Width));int y=bar.Top>screen.Top+screen.Height/2?bar.Top-Height-6:bar.Bottom+6;Location=new Point(x,Math.Max(screen.Top,Math.Min(y,screen.Bottom-Height)));Invalidate();}
        protected override void OnPaint(PaintEventArgs e){
            var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;g.TextRenderingHint=System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
            using(var p=new Pen(Color.FromArgb(70,73,91)))g.DrawRectangle(p,0,0,Width-1,Height-1);
            Label(g,"ChatGPT / Codex",12,10,14,Ink,FontStyle.Bold);
            Label(g,"Доступные лимиты",12,30,11,Muted,FontStyle.Regular);
            Label(g,"5 часов: "+(data.Fresh&&data.Five>=0?data.Five+"%":"--"),12,51,13,Mint,FontStyle.Bold);Label(g,"Сброс "+data.FiveReset,132,52,10,Muted,FontStyle.Regular);
            Label(g,"Неделя: "+(data.Fresh&&data.Week>=0?data.Week+"%":"--"),12,77,13,Violet,FontStyle.Bold);Label(g,"Сброс "+data.WeekReset,132,78,10,Muted,FontStyle.Regular);
            Label(g,data.Fresh?"Обновлено: "+data.Updated:"Нет свежих данных Codex",12,112,11,Muted,FontStyle.Regular);
        }
    }
}

internal static class Program
{
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [STAThread] static void Main(string[] args)
    {
        SetProcessDPIAware();Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
        if(args.Length==2&&args[0]=="--preview"){using(var w=new UsageWindow())w.Preview(args[1]);return;}
        bool first;
        using(var mutex=new Mutex(true,@"Local\ReuzWinRustChatGPTUsageWidget",out first)){
            if(!first)return;
            Application.Run(new UsageWindow());
        }
    }
}
