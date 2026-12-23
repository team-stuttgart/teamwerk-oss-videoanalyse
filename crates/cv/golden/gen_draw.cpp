// Golden generator for the drawing functions of hb_cv (line, circle, ellipse, rectangle,
// polylines, drawMarker, putText, getTextSize). Format: see gen.cpp.
//
// Every drawing operation is described by one row of `ops` (CV_64F, OPW columns):
//   [type, b, g, r, p0, p1, ...]
//   type 0 line       p: x1 y1 x2 y2 thickness lineType
//   type 1 circle     p: cx cy radius thickness lineType
//   type 2 ellipse    p: cx cy ax ay angle start end thickness lineType
//   type 3 rectangle  p: x1 y1 x2 y2 thickness lineType            (Point overload)
//   type 4 polylines  p: n closed thickness lineType shift x0 y0 .. x4 y4
//   type 5 marker     p: x y markerType size thickness lineType
//   type 6 putText    p: textIndex x y scale thickness lineType     (FONT_HERSHEY_SIMPLEX)
//   type 7 rectangle  p: x0 y0 x1 y1 thickness lineType            (gocv Rect: draws x0,y0 .. x1,y1)
// Usage: gen_draw <synthetic_out_dir> [<local_out_dir> <keyframe.jpg>]
#include <opencv2/imgcodecs.hpp>

#include <map>

#include "common.hpp"

static const int OPW = 24;

static std::vector<std::string> texts = {
    " !\"#$%&'()*+,-./0123456789:;<=>?@",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`",
    "abcdefghijklmnopqrstuvwxyz{|}~",
    "Tor aus Sicht des Werfers",
    "12.5 km/h",
    "0.87",
    "W\xc3\xbcrfe \xc3\xbc" "bersprungen 12\xe2\x80\x93" "Ende s",  // UTF-8: umlauts, en dash
    "Gruppe 3",
    "#7 HOME",
    "x",
    "",
};

static void apply(Mat& img, const double* o) {
    int t = (int)o[0];
    Scalar c(o[1], o[2], o[3]);
    const double* p = o + 4;
    auto I = [&](int k) { return (int)p[k]; };
    switch (t) {
        case 0: line(img, Point(I(0), I(1)), Point(I(2), I(3)), c, I(4), I(5)); break;
        case 1: circle(img, Point(I(0), I(1)), I(2), c, I(3), I(4)); break;
        case 2: ellipse(img, Point(I(0), I(1)), Size(I(2), I(3)), p[4], p[5], p[6], c, I(7), I(8)); break;
        case 3: rectangle(img, Point(I(0), I(1)), Point(I(2), I(3)), c, I(4), I(5)); break;
        case 4: {
            std::vector<std::vector<Point>> polys(1);
            for (int k = 0; k < I(0); k++) polys[0].push_back(Point(I(5 + 2 * k), I(6 + 2 * k)));
            polylines(img, polys, I(1) != 0, c, I(2), I(3), I(4));
            break;
        }
        case 5: drawMarker(img, Point(I(0), I(1)), c, I(2), I(3), I(4), I(5)); break;
        case 6: putText(img, texts[I(0)], Point(I(1), I(2)), FONT_HERSHEY_SIMPLEX, p[3], c, I(4), I(5)); break;
        // gocv (v0.43) Rectangle/RectangleWithParams: cv::rectangle(Point(x, y), Point(x + w, y + h))
        case 7: rectangle(img, Point(I(0), I(1)), Point(I(2), I(3)), c, I(4), I(5)); break;
    }
}

struct Ops {
    std::vector<std::vector<double>> rows;
    void add(int type, Scalar c, std::vector<double> p) {
        std::vector<double> r(OPW, 0.0);
        r[0] = type; r[1] = c[0]; r[2] = c[1]; r[3] = c[2];
        for (size_t k = 0; k < p.size(); k++) r[4 + k] = p[k];
        rows.push_back(r);
    }
    Mat mat() const {
        Mat m((int)rows.size(), OPW, CV_64F);
        for (size_t i = 0; i < rows.size(); i++)
            for (int k = 0; k < OPW; k++) m.at<double>((int)i, k) = rows[i][k];
        return m;
    }
};

// Backgrounds are written once ("bg/<key>"); each case names its background in
// "bgof/<case>" (the key as bytes).
static std::map<std::string, Mat> bgs;
static Mat bgKey(Writer& w, const std::string& key, const Mat& m) {
    if (!bgs.count(key)) { bgs[key] = m; w.put("bg/" + key, m); }
    return bgs[key];
}

// One case = background + ops drawn in order; writes ops, background key and result.
static void drawCase(Writer& w, const std::string& name, const std::string& bg, const Ops& ops) {
    Mat img = bgs.at(bg).clone();
    Mat m = ops.mat();
    for (int i = 0; i < m.rows; i++) apply(img, m.ptr<double>(i));
    w.put("ops/" + name, m);
    Mat k(1, (int)bg.size(), CV_8U);
    memcpy(k.data, bg.data(), bg.size());
    w.put("bgof/" + name, k);
    w.put("out/" + name, img);
}

static Scalar rcol(RNG& rng) { return Scalar(rng.uniform(0, 256), rng.uniform(0, 256), rng.uniform(0, 256)); }


// hb vision helpers (internal/vision/draw.go) replicated with the OpenCV calls they make.
static Rect cornersR(Point p1, Point p2) {
    int x0 = std::min(p1.x, p2.x), x1 = std::max(p1.x, p2.x), y0 = std::min(p1.y, p2.y), y1 = std::max(p1.y, p2.y);
    return Rect(x0, y0, x1 + 1 - x0, y1 + 1 - y0);
}
static void fillRectBlend(Mat& img, Point p1, Point p2, Scalar c, double alpha) {
    Rect r = cornersR(p1, p2) & Rect(0, 0, img.cols, img.rows);
    if (r.empty()) return;
    Mat roi = img(r);
    Mat fill(r.height, r.width, img.type(), c);
    addWeighted(fill, alpha, roi, 1 - alpha, 0, roi);
}
static void pasteBlend(Mat& img, const Mat& inset, int x, int y, double alpha) {
    Rect r(x, y, inset.cols, inset.rows);
    if ((r & Rect(0, 0, img.cols, img.rows)) != r) return;
    Mat roi = img(r);
    addWeighted(inset, alpha, roi, 1 - alpha, 0, roi);
}
static void copyInto(Mat& img, const Mat& src, int x, int y) {
    Rect r = Rect(x, y, src.cols, src.rows) & Rect(0, 0, img.cols, img.rows);
    if (r.empty()) return;
    Mat roi = img(r);
    src(r - Point(x, y)).copyTo(roi);
}
static void textOutlined(Mat& img, const std::string& s, int x, int y, Scalar c, double scale, int th) {
    putText(img, s, Point(x, y), FONT_HERSHEY_SIMPLEX, scale, Scalar(0, 0, 0), th + 2, LINE_AA);
    putText(img, s, Point(x, y), FONT_HERSHEY_SIMPLEX, scale, c, th, LINE_AA);
}

static void visionCases(const std::string& dir) {
    Writer w;
    Mat bg = noise(60, 80, CV_8UC3, 520) / 2 + Scalar(40, 40, 40);
    Mat ins = noise(11, 17, CV_8UC3, 521), src = noise(15, 20, CV_8UC3, 522);
    w.put("bg", bg); w.put("ins", ins); w.put("src", src);
    Mat img = bg.clone();
    fillRectBlend(img, Point(5, 4), Point(40, 30), Scalar(30, 140, 250), 0.65);
    fillRectBlend(img, Point(100, 80), Point(70, 50), Scalar(0, 0, 0), 0.65);
    fillRectBlend(img, Point(0, 10), Point(79, 20), Scalar(200, 10, 10), 0.3);
    w.put("fillblend", img.clone());
    img = bg.clone();
    pasteBlend(img, ins, 5, 3, 0.85);
    pasteBlend(img, ins, 70, 50, 0.85);
    pasteBlend(img, ins, 63, 49, 0.4);
    w.put("pasteblend", img.clone());
    img = bg.clone();
    copyInto(img, src, -5, -3);
    copyInto(img, src, 70, 50);
    copyInto(img, src, 30, 20);
    w.put("copyinto", img.clone());
    img = bg.clone();
    textOutlined(img, "Tor 12 \xe2\x80\x93 W\xc3\xbcrfe", 3, 20, Scalar(235, 235, 235), 0.5, 1);
    textOutlined(img, "7m", 40, 50, Scalar(0, 230, 255), 0.8, 2);
    w.put("textoutlined", img.clone());
    img = bg.clone();
    // PolylinesAA: float points * 16, rounded (Go math.Round = half away from zero)
    std::vector<std::vector<Point>> polys(1);
    double pts[][2] = {{3.3, 4.7}, {30.55, 2.25}, {55.5, 20.9}, {77.0, 58.5}, {10.125, 50.375}};
    for (auto& q : pts) polys[0].push_back(Point((int)std::round(q[0] * 16), (int)std::round(q[1] * 16)));
    polylines(img, polys, false, Scalar(0, 255, 255), 2, LINE_AA, 4);
    // vision.Rectangle: corners() max + 1, gocv draws Point(min) .. Point(max)
    rectangle(img, Point(60, 5), Point(71, 16), Scalar(255, 255, 255), 1, LINE_8);
    rectangle(img, Point(40, 40), Point(47, 47), Scalar(255, 0, 255), -1, LINE_AA);
    w.put("polyrect", img.clone());
    w.save(dir + "/vision.bin");
}

static void synthetic(const std::string& dir) {
    Writer w;
    for (size_t i = 0; i < texts.size(); i++) {
        Mat t(1, (int)texts[i].size(), CV_8U);
        memcpy(t.data, texts[i].data(), texts[i].size());
        w.put("text/" + std::to_string(i), t.cols ? t : Mat(1, 0, CV_8U));
    }
    const int LTS[] = {LINE_8, LINE_AA};
    bgKey(w, "n3", noise(60, 80, CV_8UC3, 500) / 2 + Scalar(40, 40, 40));
    bgKey(w, "n1", noise(60, 80, CV_8UC1, 501) / 2 + 40);
    const std::string bg3 = "n3", bg1 = "n1";
    Scalar red(40, 40, 255), wht(255, 255, 255), blk(0, 0, 0);
    // ---- lines ----
    for (int lt : LTS)
        for (int th : {1, 2, 3, 5}) {
            Ops o;
            o.add(0, red, {5, 5, 70, 30, (double)th, (double)lt});
            o.add(0, wht, {10, 55, 12, 2, (double)th, (double)lt});
            o.add(0, blk, {-10, 40, 90, 45, (double)th, (double)lt});   // clipped both ends
            o.add(0, Scalar(0, 255, 0), {40, 30, 40, 30, (double)th, (double)lt});  // point
            o.add(0, Scalar(255, 0, 0), {79, 0, 0, 59, (double)th, (double)lt});
            o.add(0, Scalar(9, 200, 99), {30, -20, 60, 100, (double)th, (double)lt});
            o.add(0, Scalar(200, 9, 99), {70, 10, 20, 12, (double)th, (double)lt});
            std::string k = "line/" + std::to_string(lt) + "/" + std::to_string(th);
            drawCase(w, k + "/c3", bg3, o);
            if (th <= 2) drawCase(w, k + "/c1", bg1, o);
        }
    // ---- circles ----
    for (int lt : LTS)
        for (int th : {-1, 1, 2, 3}) {
            Ops o;
            int rs[] = {0, 1, 3, 4, 6, 7, 9, 12, 14};
            for (int i = 0; i < 9; i++) o.add(1, i % 2 ? red : wht, {(double)(8 + 8 * i), (double)(10 + 5 * (i % 3)), (double)rs[i], (double)th, (double)lt});
            o.add(1, Scalar(0, 200, 255), {40, 45, 12, (double)th, (double)lt});
            o.add(1, Scalar(255, 60, 255), {2, 58, 9, (double)th, (double)lt});   // partly outside
            o.add(1, Scalar(60, 220, 60), {78, 40, 22, (double)th, (double)lt});
            std::string k = "circle/" + std::to_string(lt) + "/" + std::to_string(th);
            drawCase(w, k + "/c3", bg3, o);
            if (th <= 1) drawCase(w, k + "/c1", bg1, o);
        }
    // ---- ellipses (trackviz: axes 22x9 / 14x5, full) ----
    for (int lt : LTS)
        for (int th : {-1, 1, 2, 3}) {
            Ops o;
            if (lt == LINE_AA && (th == -1 || th == 3)) continue;
            o.add(2, red, {25, 15, 22, 9, 0, 0, 360, (double)th, (double)lt});
            o.add(2, wht, {55, 15, 14, 5, 0, 0, 360, (double)th, (double)lt});
            o.add(2, Scalar(0, 255, 255), {20, 40, 15, 8, 30, 0, 360, (double)th, (double)lt});
            o.add(2, Scalar(255, 0, 255), {55, 42, 18, 12, -20, 45, 270, (double)th, (double)lt});
            o.add(2, Scalar(255, 255, 0), {75, 55, 10, 20, 100, 10, 200, (double)th, (double)lt});
            o.add(2, Scalar(90, 0, 255), {40, 30, 2, 1, 0, 0, 360, (double)th, (double)lt});
            std::string k = "ellipse/" + std::to_string(lt) + "/" + std::to_string(th);
            drawCase(w, k + "/c3", bg3, o);
        }
    // ---- rectangles ----
    for (int lt : LTS)
        for (int th : {-1, 1, 2, 3}) {
            Ops o;
            o.add(3, red, {5, 5, 30, 20, (double)th, (double)lt});
            o.add(3, wht, {60, 50, 40, 25, (double)th, (double)lt});  // reversed corners
            o.add(3, blk, {-5, 40, 20, 70, (double)th, (double)lt});
            o.add(7, Scalar(0, 0, 170), {50, 3, 78, 15, (double)th, (double)lt});
            o.add(7, Scalar(0, 170, 0), {-3, -3, 10, 10, (double)th, (double)lt});
            o.add(7, Scalar(170, 0, 0), {70, 30, 90, 70, (double)th, (double)lt});
            std::string k = "rect/" + std::to_string(lt) + "/" + std::to_string(th);
            drawCase(w, k + "/c3", bg3, o);
            if (th <= 1) drawCase(w, k + "/c1", bg1, o);
        }
    // ---- polylines (AA with shift 4 = PolylinesAA, shift 0 = PolylinesInt, LINE_8) ----
    for (int lt : LTS)
        for (int th : {1, 2, 3})
            for (int shift : {0, 4}) {
                if (lt == LINE_8 && shift != 0) continue;  // hb: LINE_8 only via gocv.Polylines (shift 0)
                Ops o;
                double s = 1 << shift;
                for (int closed = 0; closed < 2; closed++) {
                    double oy = closed * 28;
                    o.add(4, closed ? red : wht, {5, (double)closed, (double)th, (double)lt, (double)shift,
                                                  std::round(3.3 * s), std::round((4.7 + oy) * s), std::round(30.1 * s), std::round((2.2 + oy) * s),
                                                  std::round(55.6 * s), std::round((20.9 + oy) * s), std::round(77.0 * s), std::round((8.5 + oy) * s),
                                                  std::round(40.25 * s), std::round((25.75 + oy) * s)});
                }
                o.add(4, Scalar(0, 255, 0), {3, 0, (double)th, (double)lt, (double)shift,
                                             -10 * s, 10 * s, 50 * s, -5 * s, 95 * s, 70 * s});
                o.add(4, Scalar(255, 0, 0), {1, 1, (double)th, (double)lt, (double)shift, 40 * s, 30 * s});
                std::string k = "poly/" + std::to_string(lt) + "/" + std::to_string(th) + "/" + std::to_string(shift);
                drawCase(w, k + "/c3", bg3, o);
            }
    // ---- markers ----
    {
        Ops o;
        int k = 0;
        for (int mt = 0; mt <= 7; mt++)
            for (int sz : {6, 14, 16, 5})
                for (int th : {1, 2}) {
                    o.add(5, k % 2 ? red : wht, {(double)(6 + (k % 8) * 10), (double)(6 + (k / 8) * 7), (double)mt, (double)sz, (double)th, (double)LINE_8});
                    k++;
                }
        drawCase(w, "marker/c3", bg3, o);
        Ops o2;
        o2.add(5, red, {40, 30, 1, 16, 2, (double)LINE_AA});
        o2.add(5, wht, {10, 10, 0, 6, 1, (double)LINE_AA});
        o2.add(5, wht, {79, 59, 1, 14, 2, (double)LINE_8});
        drawCase(w, "marker/aa/c3", bg3, o2);
    }
    // ---- text (1-channel canvases sized to the text; one 3-channel case per line type) ----
    {
        for (int lt : LTS)
            for (double sc : {0.3, 0.45, 0.5, 0.8}) {
                // AA (vision.Text): 0.3, 0.5 x thickness 1, 2; 0.8 x 2, 5
                // LINE_8 (gocv.PutText): 0.3, 0.45, 0.5 x thickness 1; 0.45 x 3
                bool aa = lt == LINE_AA;
                int cw = (int)(33 * 22 * sc) + 12, ch = (int)(3 * 34 * sc) + 10, lh = (int)(34 * sc);
                char key[32];
                snprintf(key, sizeof key, "t1/%.2f", sc);
                bgKey(w, key, noise(ch, cw, CV_8UC1, 502) / 3 + 30);
                for (int th : {1, 2, 3, 5}) {
                    bool want = aa ? (sc != 0.45 && ((th == 1 && sc < 0.8) || th == 2 || (th == 5 && sc == 0.8)))
                                   : (sc != 0.8 && (th == 1 || (th == 3 && sc == 0.45)));
                    if (!want) continue;
                    Ops o;
                    for (int ti = 0; ti < 3; ti++) o.add(6, ti == 1 ? Scalar(250) : Scalar(0), {(double)ti, 3, (double)(lh * (ti + 1) - 2), sc, (double)th, (double)lt});
                    char buf[64];
                    snprintf(buf, sizeof buf, "text/%d/%.2f/%d", lt, sc, th);
                    drawCase(w, std::string(buf) + "/ascii", key, o);
                }
                // misc texts, TextOutlined style (black thickness 3, then colour thickness 1)
                if (sc > 0.45) continue;
                int mw = (int)(26 * 22 * sc) + 12, mh = (int)(8 * 26 * sc) + 10, ml = (int)(26 * sc);
                snprintf(key, sizeof key, "t1m/%.2f", sc);
                bgKey(w, key, noise(mh, mw, CV_8UC1, 503) / 3 + 30);
                Ops o;
                for (int ti = 3; ti < (int)texts.size(); ti++) {
                    double y = ml * (ti - 2);
                    o.add(6, Scalar(0), {(double)ti, 4, y, sc, 3, (double)lt});
                    o.add(6, Scalar(235), {(double)ti, 4, y, sc, 1, (double)lt});
                }
                o.add(6, Scalar(255), {3, -20, 5, sc, 1, (double)lt});    // clipped
                o.add(6, Scalar(255), {4, (double)(mw - 30), (double)(mh - 2), sc, 2, (double)lt});
                char buf[64];
                snprintf(buf, sizeof buf, "text/%d/%.2f", lt, sc);
                drawCase(w, std::string(buf) + "/misc", key, o);
            }
        bgKey(w, "t3", noise(40, 330, CV_8UC3, 504) / 3 + Scalar(30, 30, 30));
        for (int lt : LTS) {
            Ops o;
            o.add(6, Scalar(0, 0, 0), {3, 4, 16, 0.5, 3, (double)lt});
            o.add(6, Scalar(0, 230, 255), {3, 4, 16, 0.5, 1, (double)lt});
            o.add(6, Scalar(40, 40, 255), {6, 4, 34, 0.6, 2, (double)lt});
            drawCase(w, "text/" + std::to_string(lt) + "/c3", "t3", o);
        }
        // getTextSize table: rows = text x scale x thickness, cols = w h baseline
        std::vector<double> scales = {0.3, 0.4, 0.45, 0.5, 0.6, 0.8, 1.0, 1.7};
        std::vector<int> ths = {1, 2, 3, 5};
        Mat ts((int)(texts.size() * scales.size() * ths.size()), 6, CV_64F);
        int r = 0;
        for (size_t ti = 0; ti < texts.size(); ti++)
            for (double sc : scales)
                for (int th : ths) {
                    int base = 0;
                    Size s = getTextSize(texts[ti], FONT_HERSHEY_SIMPLEX, sc, th, &base);
                    double* q = ts.ptr<double>(r++);
                    q[0] = (double)ti; q[1] = sc; q[2] = th; q[3] = s.width; q[4] = s.height; q[5] = base;
                }
        w.put("textsize", ts);
    }
    // ---- random ops: 11 canvases x 12 ops, 3 channels, plus 5 grey canvases ----
    {
        RNG rng(503);
        bgKey(w, "r3", noise(48, 64, CV_8UC3, 505));
        bgKey(w, "r1", noise(48, 64, CV_8UC1, 506));
        for (int cidx = 0; cidx < 16; cidx++) {
            Ops o;
            for (int k = 0; k < 12; k++) {
                int t = rng.uniform(0, 8);
                int lt = rng.uniform(0, 2) ? LINE_AA : LINE_8;
                Scalar c = rcol(rng);
                auto X = [&]() { return (double)rng.uniform(-20, 84); };
                auto Y = [&]() { return (double)rng.uniform(-20, 68); };
                switch (t) {
                    case 0: o.add(0, c, {X(), Y(), X(), Y(), (double)rng.uniform(1, 7), (double)lt}); break;
                    case 1: o.add(1, c, {X(), Y(), (double)rng.uniform(0, 30), (double)rng.uniform(-1, 6), (double)lt}); break;
                    case 2: o.add(2, c, {X(), Y(), (double)rng.uniform(0, 30), (double)rng.uniform(0, 30), (double)rng.uniform(-90, 400),
                                         (double)rng.uniform(-90, 400), (double)rng.uniform(-90, 400), (double)rng.uniform(-1, 6), (double)lt}); break;
                    case 3: o.add(3, c, {X(), Y(), X(), Y(), (double)rng.uniform(-1, 6), (double)lt}); break;
                    case 4: {
                        int n = rng.uniform(1, 6), sh = rng.uniform(0, 2) * 4;
                        std::vector<double> p = {(double)n, (double)rng.uniform(0, 2), (double)rng.uniform(0, 5), (double)lt, (double)sh};
                        for (int q = 0; q < 5; q++) {
                            p.push_back(q < n ? (double)rng.uniform(-20 << sh, 84 << sh) : 0.0);
                            p.push_back(q < n ? (double)rng.uniform(-20 << sh, 68 << sh) : 0.0);
                        }
                        o.add(4, c, p);
                        break;
                    }
                    case 5: o.add(5, c, {X(), Y(), (double)rng.uniform(0, 7), (double)rng.uniform(0, 30), (double)rng.uniform(1, 4), (double)lt}); break;
                    case 6: o.add(6, c, {(double)rng.uniform(0, (int)texts.size()), X(), Y(), rng.uniform(0.25, 1.5), (double)rng.uniform(1, 5), (double)lt}); break;
                    case 7: o.add(7, c, {X(), Y(), X(), Y(), (double)rng.uniform(-1, 6), (double)lt}); break;
                }
            }
            // rectangle(Point) requires sorted? no; Rect needs x0<=x1: canonicalise type 7
            for (auto& r : o.rows)
                if (r[0] == 7) {
                    if (r[4] > r[6]) std::swap(r[4], r[6]);
                    if (r[5] > r[7]) std::swap(r[5], r[7]);
                }
            drawCase(w, "rand/" + std::to_string(cidx), cidx < 11 ? "r3" : "r1", o);
        }
    }
    w.save(dir + "/draw.bin");
}

static void local(const std::string& dir, const std::string& jpg) {
    Mat img = imread(jpg, IMREAD_COLOR);
    if (img.empty()) { fprintf(stderr, "cannot read %s\n", jpg.c_str()); exit(1); }
    Writer w;
    // overlay-like drawing on the real frame (hb overlay / analysis / annotate)
    Ops o;
    RNG rng(510);
    std::vector<double> pl = {6, 0, 2, (double)LINE_AA, 4};
    for (int k = 0; k < 6; k++) { pl.push_back(rng.uniform(0, 1280 * 16)); pl.push_back(rng.uniform(0, 720 * 16)); }
    pl[0] = 5; pl.resize(15);
    o.add(4, Scalar(0, 255, 255), pl);
    for (int k = 0; k < 40; k++) {
        double x = rng.uniform(0, 1280), y = rng.uniform(0, 720);
        o.add(1, Scalar(255, 255, 255), {x, y, 9, -1, (double)LINE_AA});
        o.add(1, rcol(rng), {x, y, 9, 3, (double)LINE_AA});
        o.add(6, Scalar(0, 0, 0), {(double)rng.uniform(3, 9), x - 18, y, 0.8, 5, (double)LINE_AA});
        o.add(6, rcol(rng), {(double)rng.uniform(3, 9), x - 18, y, 0.8, 2, (double)LINE_AA});
        o.add(2, rcol(rng), {x, y + 30, 22, 9, 0, 0, 360, 3, (double)LINE_8});
        o.add(5, rcol(rng), {x + 20, y, 1, 16, 2, (double)LINE_8});
        o.add(0, rcol(rng), {x, y, x + rng.uniform(-200, 200), y + rng.uniform(-200, 200), 2, (double)LINE_AA});
    }
    o.add(3, Scalar(0, 0, 0), {8, 8, 300, 40, -1, (double)LINE_8});
    o.add(6, Scalar(255, 255, 255), {6, 16, 30, 0.6, 1, (double)LINE_AA});
    bgKey(w, "frame", img);
    drawCase(w, "frame", "frame", o);
    w.save(dir + "/draw_frame.bin");
}

int main(int argc, char** argv) {
    if (argc < 2) { fprintf(stderr, "usage: gen_draw <dir> [<localdir> <jpg>]\n"); return 2; }
    synthetic(argv[1]);
    visionCases(argv[1]);
    if (argc >= 4) local(argv[2], argv[3]);
    return 0;
}
