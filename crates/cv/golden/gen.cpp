// Golden generator for rust/crates/cv: applies the OpenCV operations used by hb
// (via gocv) to deterministic inputs and writes inputs + outputs as raw binary.
//
// File format (little endian):
//   "HBG1" u32 count
//   count x { u16 name_len, name, i32 depth (0=u8,4=i32,5=f32,6=f64), i32 rows, i32 cols, i32 channels, data }
//
// Usage: gen <synthetic_out_dir> [<local_out_dir> <keyframe.jpg>]
// Build and run: see ../README.md (golden/gen.sh).
#include <opencv2/core.hpp>
#include <opencv2/imgproc.hpp>
#include <opencv2/imgcodecs.hpp>
#include <opencv2/dnn.hpp>
#include <cstdio>
#include <cstdint>
#include <string>
#include <vector>
#include <map>

#include "common.hpp"

using namespace cv;

static const char* interpName(int i) {
    switch (i) {
        case INTER_NEAREST: return "nearest";
        case INTER_LINEAR: return "linear";
        case INTER_CUBIC: return "cubic";
        case INTER_AREA: return "area";
    }
    return "?";
}

static std::string sz(Size s) { return std::to_string(s.width) + "x" + std::to_string(s.height); }

// Resize cases: rs/<input>/<interp>/<WxH>
static void resizeCases(Writer& w, const std::string& inName, const Mat& in, const std::vector<Size>& sizes,
                        const std::vector<int>& interps) {
    w.put("in/" + inName, in);
    for (int ip : interps)
        for (Size s : sizes) {
            Mat out;
            resize(in, out, s, 0, 0, ip);
            w.put("rs/" + inName + "/" + interpName(ip) + "/" + sz(s), out);
        }
}

static void synthetic(const std::string& dir) {
    const std::vector<int> allInterp = {INTER_NEAREST, INTER_LINEAR, INTER_CUBIC, INTER_AREA};
    // ---- color ----
    {
        Writer w;
        Mat a = noise(23, 37, CV_8UC3, 1), b = gradient(67, 101, 3), c = noise(5, 3, CV_8UC3, 2);
        for (auto& p : std::vector<std::pair<std::string, Mat>>{{"n37x23", a}, {"g101x67", b}, {"n3x5", c}}) {
            w.put("in/" + p.first, p.second);
            Mat g, r, l;
            cvtColor(p.second, g, COLOR_BGR2GRAY);
            cvtColor(p.second, r, COLOR_BGR2RGB);
            cvtColor(p.second, l, COLOR_BGR2Lab);
            w.put("gray/" + p.first, g);
            w.put("rgb/" + p.first, r);
            w.put("lab/" + p.first, l);
        }
        w.save(dir + "/color.bin");
    }
    // ---- resize u8 ----
    {
        Writer w;
        std::vector<Size> s37 = {{20, 13}, {18, 11}, {74, 46}, {100, 40}, {7, 5}, {13, 50}, {37, 12}, {9, 23}};
        std::vector<Size> s64 = {{32, 24}, {16, 12}, {128, 96}, {256, 192}, {21, 16}, {48, 36}, {40, 30}, {96, 72}, {160, 48}, {10, 16}};
        std::vector<Size> s64r = {{32, 24}, {16, 12}, {128, 96}, {21, 16}, {48, 36}, {10, 16}};
        resizeCases(w, "c1n37x23", noise(23, 37, CV_8UC1, 3), s37, allInterp);
        resizeCases(w, "c1u37x23", noise(23, 37, CV_8UC1, 14), {{111, 69}}, allInterp);
        resizeCases(w, "c3n37x23", noise(23, 37, CV_8UC3, 4), s37, allInterp);
        resizeCases(w, "c1n64x48", noise(48, 64, CV_8UC1, 5), s64, allInterp);
        resizeCases(w, "c3n64x48", noise(48, 64, CV_8UC3, 6), s64r, allInterp);
        resizeCases(w, "c1s64x48", smooth(48, 64, CV_8UC1, 7), s64r, allInterp);
        // jersey/ppocr shaped grey crops (carotene paths: downsample 1<s<=2, chan for s<=1 or s>2)
        resizeCases(w, "c1n150x48", noise(48, 150, CV_8UC1, 8), {{100, 32}, {160, 48}, {75, 24}, {225, 72}}, {INTER_LINEAR, INTER_CUBIC});
        resizeCases(w, "c1n300x96", noise(96, 300, CV_8UC1, 9), {{100, 32}, {160, 48}, {150, 48}}, {INTER_LINEAR});
        resizeCases(w, "c1n31x22", noise(22, 31, CV_8UC1, 10), {{100, 32}, {68, 48}, {62, 44}, {124, 88}, {8, 8}, {40, 9}}, {INTER_LINEAR, INTER_CUBIC, INTER_AREA});
        // f32
        resizeCases(w, "f1n37x23", noise(23, 37, CV_32FC1, 11), {{20, 13}, {74, 46}, {7, 5}, {9, 23}, {18, 11}, {37, 12}}, allInterp);
        resizeCases(w, "f3n37x23", noise(23, 37, CV_32FC3, 12), {{20, 13}, {9, 23}, {18, 11}}, allInterp);
        // nearest with fx (annotate magnifier: 41x41 crop, z=4)
        {
            Mat in = noise(41, 41, CV_8UC3, 13), out;
            w.put("in/mag41", in);
            resize(in, out, Size(), 4, 4, INTER_NEAREST);
            w.put("rsfx/mag41/nearest/4", out);
        }
        w.save(dir + "/resize.bin");
    }
    // ---- threshold / arithmetic ----
    {
        Writer w;
        Mat a = noise(23, 37, CV_8UC1, 20), b = noise(23, 37, CV_8UC1, 21), s = smooth(67, 101, CV_8UC1, 22);
        w.put("in/a", a); w.put("in/b", b); w.put("in/s", s);
        Mat t;
        threshold(a, t, 0, 255, THRESH_BINARY); w.put("thr/a/bin/0", t);
        threshold(a, t, 30, 255, THRESH_BINARY); w.put("thr/a/bin/30", t);
        threshold(a, t, 200, 255, THRESH_BINARY_INV); w.put("thr/a/bininv/200", t);
        for (auto& p : std::vector<std::pair<std::string, Mat>>{{"a", a}, {"s", s}}) {
            double v = threshold(p.second, t, 0, 255, THRESH_BINARY | THRESH_OTSU);
            w.put("thr/" + p.first + "/otsu/bin", t);
            w.put("thrval/" + p.first + "/otsu", Mat(1, 1, CV_64F, Scalar(v)));
            threshold(p.second, t, 0, 255, THRESH_BINARY_INV | THRESH_OTSU);
            w.put("thr/" + p.first + "/otsu/bininv", t);
        }
        Mat r;
        absdiff(a, b, r); w.put("absdiff", r);
        min(a, b, r); w.put("min", r);
        bitwise_and(a, b, r); w.put("and", r);
        bitwise_not(a, r); w.put("not", r);
        // addWeighted on BGR (trackviz 0.25/0.75, draw alpha)
        Mat x3 = noise(23, 37, CV_8UC3, 23), y3 = noise(23, 37, CV_8UC3, 24);
        Mat x4 = noise(16, 64, CV_8UC3, 25), y4 = noise(16, 64, CV_8UC3, 26);
        w.put("in/x3", x3); w.put("in/y3", y3); w.put("in/x4", x4); w.put("in/y4", y4);
        double alphas[] = {0.25, 0.35, 0.4, 0.5, 0.6, 0.7, 0.1234, 0.85};
        for (double al : alphas) {
            char buf[64];
            addWeighted(x3, al, y3, 1 - al, 0, r);
            snprintf(buf, sizeof buf, "aw/x3/%.4f", al); w.put(buf, r);
            addWeighted(x4, al, y4, 1 - al, 0, r);
            snprintf(buf, sizeof buf, "aw/x4/%.4f", al); w.put(buf, r);
        }
        // constant-fill blend like FillRectBlend (fill = solid colour)
        Mat fill(23, 37, CV_8UC3, Scalar(30, 140, 250));
        w.put("in/fill", fill);
        for (double al : alphas) {
            char buf[64];
            addWeighted(fill, al, y3, 1 - al, 0, r);
            snprintf(buf, sizeof buf, "aw/fill/%.4f", al); w.put(buf, r);
        }
        // blends into a sub-region of a larger image (PasteBlend / FillRectBlend / minimap)
        {
            Mat base = noise(23, 37, CV_8UC3, 27);
            w.put("in/base", base);
            Mat ins = noise(11, 17, CV_8UC3, 28);
            w.put("in/ins", ins);
            Mat full = noise(4, 37, CV_8UC3, 29);
            w.put("in/full", full);
            for (double al : {0.25, 0.35, 0.6, 0.1234}) {
                char buf[64];
                Mat img = base.clone();
                Mat roi = img(Rect(5, 3, 17, 11));
                addWeighted(ins, al, roi, 1 - al, 0, roi);
                snprintf(buf, sizeof buf, "awroi/ins/%.4f", al); w.put(buf, img);
                img = base.clone();
                Mat roi2 = img(Rect(0, 7, 37, 4));
                addWeighted(full, al, roi2, 1 - al, 0, roi2);
                snprintf(buf, sizeof buf, "awroi/full/%.4f", al); w.put(buf, img);
                img = base.clone();
                Mat roi3 = img(Rect(5, 3, 17, 11));
                addWeighted(roi3, al, ins, 1 - al, 0, roi3);
                snprintf(buf, sizeof buf, "awroi/rev/%.4f", al); w.put(buf, img);
            }
        }
        // many alphas on a buffer whose length is not a multiple of 8 (scalar tail)
        {
            Mat p = noise(1, 31, CV_8UC3, 34), q = noise(1, 31, CV_8UC3, 35);
            w.put("in/p", p); w.put("in/q", q);
            RNG rng(36);
            Mat al(200, 1, CV_64F);
            Mat outs(200, 93, CV_8UC1);
            for (int i = 0; i < 200; i++) {
                double a = rng.uniform(0.0, 1.0);
                if (i < 20) a = i / 20.0;
                al.at<double>(i) = a;
                Mat r2;
                addWeighted(p, a, q, 1 - a, 0, r2);
                memcpy(outs.ptr(i), r2.data, 93);
            }
            w.put("awmany/alpha", al); w.put("awmany/out", outs);
        }
        // Otsu on many small images
        {
            RNG rng(37);
            Mat ims(60, 400, CV_8UC1), vals(60, 1, CV_64F);
            for (int i = 0; i < 60; i++) {
                Mat im(20, 20, CV_8UC1);
                int lo = rng.uniform(0, 128), hi = rng.uniform(lo + 1, 256);
                rng.fill(im, RNG::UNIFORM, lo, hi);
                if (i % 3 == 0) { // bimodal
                    for (int k = 0; k < 400; k += 2) im.data[k] = (uchar)rng.uniform(0, 60);
                }
                memcpy(ims.ptr(i), im.data, 400);
                Mat t;
                vals.at<double>(i) = threshold(im, t, 0, 255, THRESH_BINARY | THRESH_OTSU);
            }
            w.put("otsumany/in", ims); w.put("otsumany/val", vals);
        }
        w.save(dir + "/arith.bin");
    }
    // ---- laplacian / meanStdDev / border / concat ----
    {
        Writer w;
        Mat a = noise(23, 37, CV_8UC1, 30), g = gradient(67, 101, 1);
        for (auto& p : std::vector<std::pair<std::string, Mat>>{{"a", a}, {"g", g}}) {
            w.put("in/" + p.first, p.second);
            Mat lap, mean, sd;
            Laplacian(p.second, lap, CV_64F, 1, 1, 0, BORDER_DEFAULT);
            meanStdDev(lap, mean, sd);
            w.put("lap/" + p.first, lap);
            w.put("msd/" + p.first, (Mat_<double>(1, 2) << mean.at<double>(0), sd.at<double>(0)));
        }
        Mat c3 = noise(23, 37, CV_8UC3, 31);
        w.put("in/c3", c3);
        Mat o;
        copyMakeBorder(a, o, 0, 0, 13, 14, BORDER_CONSTANT, Scalar(77, 0, 0, 0)); w.put("border/a", o);
        copyMakeBorder(c3, o, 20, 20, 20, 20, BORDER_CONSTANT, Scalar(0, 0, 0, 0)); w.put("border/c3", o);
        copyMakeBorder(c3, o, 1, 2, 3, 4, BORDER_CONSTANT, Scalar(10, 20, 30, 0)); w.put("border/c3b", o);
        Mat d3 = noise(23, 11, CV_8UC3, 32), e3 = noise(5, 37, CV_8UC3, 33);
        w.put("in/d3", d3); w.put("in/e3", e3);
        hconcat(c3, d3, o); w.put("hconcat", o);
        vconcat(c3, e3, o); w.put("vconcat", o);
        w.save(dir + "/misc.bin");
    }
    // ---- morphology / connected components ----
    {
        Writer w;
        std::vector<std::pair<std::string, Mat>> bins;
        {
            Mat s = smooth(23, 37, CV_8UC1, 40), b;
            threshold(s, b, 128, 255, THRESH_BINARY); bins.push_back({"s37", b});
            Mat n = noise(23, 37, CV_8UC1, 41);
            threshold(n, b, 180, 255, THRESH_BINARY); bins.push_back({"n37", b});
            Mat s2 = smooth(67, 101, CV_8UC1, 42);
            threshold(s2, b, 150, 255, THRESH_BINARY); bins.push_back({"s101", b});
            Mat n2 = noise(67, 101, CV_8UC1, 43);
            threshold(n2, b, 128, 255, THRESH_BINARY); bins.push_back({"n101", b});
            Mat n3 = noise(40, 64, CV_8UC1, 44);
            threshold(n3, b, 240, 255, THRESH_BINARY); bins.push_back({"sparse64", b});
            Mat z = Mat::zeros(9, 13, CV_8UC1); bins.push_back({"zero", z});
            Mat f = Mat(9, 13, CV_8UC1, Scalar(255)); bins.push_back({"full", f});
            Mat odd = noise(7, 5, CV_8UC1, 45);
            threshold(odd, b, 100, 255, THRESH_BINARY); bins.push_back({"odd5x7", b});
        }
        Mat kernel = getStructuringElement(MORPH_RECT, Size(2, 2));
        w.put("kernel2x2", kernel);
        for (auto& p : bins) {
            w.put("in/" + p.first, p.second);
            Mat o;
            morphologyEx(p.second, o, MORPH_OPEN, kernel);
            w.put("open/" + p.first, o);
            Mat labels, stats, cents;
            int n = connectedComponentsWithStats(p.second, labels, stats, cents);
            w.put("cc/" + p.first + "/labels", labels);
            w.put("cc/" + p.first + "/stats", stats);
            w.put("cc/" + p.first + "/cents", cents);
            w.put("cc/" + p.first + "/n", Mat(1, 1, CV_32S, Scalar(n)));
        }
        w.save(dir + "/morph.bin");
    }
    // ---- NMS ----
    {
        Writer w;
        RNG rng(50);
        for (int t = 0; t < 6; t++) {
            int n = t == 0 ? 1 : 10 + 15 * t;
            std::vector<Rect> rects;
            std::vector<float> scores;
            Mat rm(n, 4, CV_32S), sm(n, 1, CV_32F);
            for (int i = 0; i < n; i++) {
                int x = rng.uniform(0, 200), y = rng.uniform(0, 100);
                int ww = rng.uniform(0, 60), hh = rng.uniform(0, 60);
                if (t == 5 && i % 3 == 0) { ww = 0; }
                rects.push_back(Rect(x, y, ww, hh));
                float s = rng.uniform(0.f, 1.f);
                if (t >= 3 && i % 4 == 0) s = 0.5f; // ties
                scores.push_back(s);
                rm.at<int>(i, 0) = x; rm.at<int>(i, 1) = y; rm.at<int>(i, 2) = x + ww; rm.at<int>(i, 3) = y + hh;
                sm.at<float>(i) = s;
            }
            float sth[] = {0.1f, 0.3f, 0.5f};
            for (float st : sth) {
                std::vector<int> idx;
                dnn::NMSBoxes(rects, scores, st, 0.5f, idx, 1.f, 0);
                char buf[64];
                snprintf(buf, sizeof buf, "nms/%d/%.1f", t, st);
                Mat im((int)idx.size(), 1, CV_32S);
                for (size_t i = 0; i < idx.size(); i++) im.at<int>((int)i) = idx[i];
                w.put(std::string(buf), im.empty() ? Mat(0, 1, CV_32S) : im);
            }
            w.put("in/rects/" + std::to_string(t), rm);
            w.put("in/scores/" + std::to_string(t), sm);
        }
        w.save(dir + "/nms.bin");
    }
    // ---- blobFromImage ----
    {
        Writer w;
        Mat p = noise(32, 32, CV_8UC3, 60);
        w.put("in/p32", p);
        w.put("blob/p32", dnn::blobFromImage(p, 1.0, Size(32, 32), Scalar(0, 0, 0, 0), false, false));
        std::vector<std::pair<std::string, Mat>> grays = {
            {"g37x23", noise(23, 37, CV_8UC1, 61)}, {"g300x96", noise(96, 300, CV_8UC1, 62)},
            {"g150x48", noise(48, 150, CV_8UC1, 63)}, {"g100x32", noise(32, 100, CV_8UC1, 64)},
            {"g50x16", noise(16, 50, CV_8UC1, 65)}, {"g120x40", smooth(40, 120, CV_8UC1, 66)}};
        for (auto& g : grays) {
            w.put("in/" + g.first, g.second);
            w.put("blob/" + g.first, dnn::blobFromImage(g.second, 1.0 / 127.5, Size(100, 32), Scalar(127.5, 0, 0, 0), false, false));
        }
        w.save(dir + "/blob.bin");
    }
    // ---- remap ----
    {
        Writer w;
        Mat s1 = noise(48, 64, CV_8UC1, 70), s3 = noise(48, 64, CV_8UC3, 71);
        w.put("in/s1", s1); w.put("in/s3", s3);
        RNG rng(72);
        std::vector<Size> ds = {{50, 40}, {3, 5}, {37, 23}};
        for (Size d : ds) {
            Mat mx(d, CV_32F), my(d, CV_32F);
            for (int y = 0; y < d.height; y++)
                for (int x = 0; x < d.width; x++) {
                    float fx = rng.uniform(-3.f, 67.f), fy = rng.uniform(-3.f, 51.f);
                    int r = rng.uniform(0, 10);
                    if (r == 0) { fx = -1; fy = -1; }
                    if (r == 1) { fx = std::round(fx); }
                    if (r == 2) { fx = std::round(fx * 32) / 32 + 1.f / 64; } // exact half step: rounding tie
                    mx.at<float>(y, x) = fx; my.at<float>(y, x) = fy;
                }
            std::string k = sz(d);
            w.put("in/mx/" + k, mx); w.put("in/my/" + k, my);
            Mat o;
            remap(s1, o, mx, my, INTER_LINEAR, BORDER_CONSTANT, Scalar(0, 0, 0, 255)); w.put("remap/s1/" + k, o);
            remap(s3, o, mx, my, INTER_LINEAR, BORDER_CONSTANT, Scalar(0, 0, 0, 0)); w.put("remap/s3/" + k, o);
        }
        // smooth map (keyframes panorama style): scale + shift
        Mat mx(60, 80, CV_32F), my(60, 80, CV_32F);
        for (int y = 0; y < 60; y++)
            for (int x = 0; x < 80; x++) {
                mx.at<float>(y, x) = (float)((x + 0.5) * 0.83 - 0.5 + 0.1 * y);
                my.at<float>(y, x) = (float)((y + 0.5) * 0.77 - 0.5 + 0.05 * x);
            }
        w.put("in/mx/smooth", mx); w.put("in/my/smooth", my);
        Mat o;
        remap(s1, o, mx, my, INTER_LINEAR, BORDER_CONSTANT, Scalar(0, 0, 0, 255)); w.put("remap/s1/smooth", o);
        remap(s3, o, mx, my, INTER_LINEAR, BORDER_CONSTANT, Scalar(0, 0, 0, 0)); w.put("remap/s3/smooth", o);
        w.save(dir + "/remap.bin");
    }
    // ---- perspective ----
    {
        Writer w;
        Mat s3 = noise(67, 101, CV_8UC3, 80);
        w.put("in/s3", s3);
        std::vector<std::vector<Point2f>> quads = {
            {{10.3f, 12.7f}, {90.1f, 8.2f}, {95.5f, 60.4f}, {5.25f, 55.5f}},
            {{20.f, 20.f}, {80.f, 25.f}, {78.f, 50.f}, {22.f, 47.f}},
            {{-5.f, 3.f}, {120.f, -4.f}, {110.f, 70.f}, {0.5f, 66.f}},
        };
        std::vector<Size> outs = {{60, 20}, {150, 40}, {33, 77}};
        for (size_t q = 0; q < quads.size(); q++) {
            Size W = outs[q];
            std::vector<Point2f> dst = {{0, 0}, {(float)W.width, 0}, {(float)W.width, (float)W.height}, {0, (float)W.height}};
            Mat M = getPerspectiveTransform(quads[q], dst);
            Mat qm(4, 2, CV_32F);
            for (int i = 0; i < 4; i++) { qm.at<float>(i, 0) = quads[q][i].x; qm.at<float>(i, 1) = quads[q][i].y; }
            std::string k = std::to_string(q);
            w.put("in/quad/" + k, qm);
            w.put("M/" + k, M);
            Mat o;
            warpPerspective(s3, o, M, W);
            w.put("warp/" + k + "/" + sz(W), o);
        }
        w.save(dir + "/warp.bin");
    }
}

static void local(const std::string& dir, const std::string& jpg) {
    Mat img = imread(jpg, IMREAD_COLOR);
    if (img.empty()) { fprintf(stderr, "cannot read %s\n", jpg.c_str()); exit(1); }
    Mat gray;
    cvtColor(img, gray, COLOR_BGR2GRAY);
    {
        Writer w;
        w.put("in/frame", img);
        w.put("gray/frame", gray);
        w.put("imread_gray/frame", imread(jpg, IMREAD_GRAYSCALE));
        Mat lab; cvtColor(img, lab, COLOR_BGR2Lab); w.put("lab/frame", lab);
        Mat o;
        // Motion.Step / keyframes: area to half size (BGR) and other sizes
        resize(img, o, Size(img.cols / 2, img.rows / 2), 0, 0, INTER_AREA); w.put("rs/frame/area/half", o);
        resize(img, o, Size(427, 240), 0, 0, INTER_AREA); w.put("rs/frame/area/427x240", o);
        resize(img, o, Size(img.cols / 4, img.rows / 4), 0, 0, INTER_AREA); w.put("rs/frame/area/quarter", o);
        resize(gray, o, Size(gray.cols / 2, gray.rows / 2), 0, 0, INTER_AREA); w.put("rs/gray/area/half", o);
        resize(gray, o, Size(gray.cols / 2, gray.rows / 2), 0, 0, INTER_LINEAR); w.put("rs/gray/linear/half", o);
        resize(gray, o, Size(400, 225), 0, 0, INTER_AREA); w.put("rs/gray/area/400x225", o);
        // YOLOX tile: square region scaled to 640
        Rect roi(280, 0, 720, 720);
        Mat tile = img(roi), res;
        resize(tile, res, Size(640, 640), 0, 0, INTER_LINEAR); w.put("rs/tile720/linear/640x640", res);
        Mat padded(640, 640, CV_8UC3, Scalar(114, 114, 114));
        Rect roi2(0, 300, 1280, 420);
        Mat tile2 = img(roi2), res2;
        double scale = 640.0 / 1280;
        int nw = (int)std::round(1280 * scale), nh = (int)std::round(420 * scale);
        resize(tile2, res2, Size(nw, nh), 0, 0, INTER_LINEAR); w.put("rs/tile1280x420/linear/" + sz(Size(nw, nh)), res2);
        res2.copyTo(padded(Rect(0, 0, nw, nh)));
        w.put("blob/letterbox", dnn::blobFromImage(padded, 1.0, Size(640, 640), Scalar(0, 0, 0, 0), false, false));
        w.put("in/letterbox", padded);
        // reid crop: linear to 128x256 then BGR2RGB
        Mat crop = img(Rect(600, 300, 61, 147)), rr, rgb;
        resize(crop, rr, Size(128, 256), 0, 0, INTER_LINEAR); w.put("rs/crop61x147/linear/128x256", rr);
        cvtColor(rr, rgb, COLOR_BGR2RGB); w.put("rgb/reid", rgb);
        // possessionui zoom: cubic 2x of a quarter region
        Mat q = img(Rect(320, 180, 640, 360)), big;
        resize(q, big, Size(1280, 720), 0, 0, INTER_CUBIC); w.put("rs/q640x360/cubic/1280x720", big);
        // grey crops: jersey cubic to height 40, ppocr linear to 48, digits area
        Mat gc = gray(Rect(700, 400, 23, 31)), gcb;
        int ww = (int)(23 * (40.0 / 31));
        resize(gc, gcb, Size(ww, 40), 0, 0, INTER_CUBIC); w.put("rs/gc23x31/cubic/" + sz(Size(ww, 40)), gcb);
        Mat gp = gray(Rect(500, 350, 70, 35)), gpo;
        resize(gp, gpo, Size(96, 48), 0, 0, INTER_LINEAR); w.put("rs/gp70x35/linear/96x48", gpo);
        Mat gp2 = gray(Rect(500, 350, 130, 90)), gpo2;
        resize(gp2, gpo2, Size(70, 48), 0, 0, INTER_LINEAR); w.put("rs/gp130x90/linear/70x48", gpo2);
        Mat gd = gray(Rect(800, 420, 13, 27)), gdo;
        resize(gd, gdo, Size(10, 16), 0, 0, INTER_AREA); w.put("rs/gd13x27/area/10x16", gdo);
        // players contact sheet: BGR crop area resize
        Mat pc = img(Rect(100, 200, 83, 171)), pco;
        resize(pc, pco, Size(60, 120), 0, 0, INTER_AREA); w.put("rs/pc83x171/area/60x120", pco);
        w.put("in/crop61x147", crop.clone());
        w.put("in/q640x360", q.clone());
        w.put("in/gc23x31", gc.clone());
        w.put("in/gp70x35", gp.clone());
        w.put("in/gp130x90", gp2.clone());
        w.put("in/gd13x27", gd.clone());
        w.put("in/pc83x171", pc.clone());
        // jersey read(): blob from grey crop
        w.put("blob/gp70x35", dnn::blobFromImage(gp, 1.0 / 127.5, Size(100, 32), Scalar(127.5, 0, 0, 0), false, false));
        // sharpness
        Mat lap, mean, sd;
        Laplacian(gray, lap, CV_64F, 1, 1, 0, BORDER_DEFAULT);
        meanStdDev(lap, mean, sd);
        w.put("msd/gray", (Mat_<double>(1, 2) << mean.at<double>(0), sd.at<double>(0)));
        // motion diff pipeline on two shifted frames
        Mat g1, g2;
        resize(img, o, Size(640, 360), 0, 0, INTER_AREA); cvtColor(o, g1, COLOR_BGR2GRAY);
        Mat shifted = img(Rect(6, 4, 1274, 716)).clone(), sm;
        resize(shifted, sm, Size(640, 360), 0, 0, INTER_AREA); cvtColor(sm, g2, COLOR_BGR2GRAY);
        w.put("motion/g1", g1); w.put("motion/g2", g2);
        Mat d, t, labels, stats, cents;
        absdiff(g1, g2, d);
        threshold(d, t, 30, 255, THRESH_BINARY);
        w.put("motion/bin", t);
        connectedComponentsWithStats(t, labels, stats, cents);
        w.put("cc/motion/labels", labels); w.put("cc/motion/stats", stats); w.put("cc/motion/cents", cents);
        // remap of the real frame (keyframes panorama): BGR, and grey (Motion.warp)
        Mat mx(360, 640, CV_32F), my(360, 640, CV_32F);
        for (int y = 0; y < 360; y++)
            for (int x = 0; x < 640; x++) {
                double a = 0.03;
                double u = (x - 320) * std::cos(a) - (y - 180) * std::sin(a);
                double v = (x - 320) * std::sin(a) + (y - 180) * std::cos(a);
                mx.at<float>(y, x) = (float)(u * 1.9 + 640 + 3.3);
                my.at<float>(y, x) = (float)(v * 1.9 + 360 - 2.1);
            }
        w.put("in/mx/frame", mx); w.put("in/my/frame", my);
        remap(img, o, mx, my, INTER_LINEAR, BORDER_CONSTANT, Scalar()); w.put("remap/frame", o);
        Mat g1x = mx * 0.5f, g1y = my * 0.5f;
        remap(g1, o, g1x, g1y, INTER_LINEAR, BORDER_CONSTANT, Scalar(0, 0, 0, 255)); w.put("remap/g1", o);
        w.put("in/mx/g1", g1x); w.put("in/my/g1", g1y);
        // scoreboard rectify
        std::vector<Point2f> quad = {{1000.3f, 40.6f}, {1210.8f, 52.1f}, {1205.2f, 120.9f}, {996.4f, 110.2f}};
        Size W(320, 100);
        std::vector<Point2f> dq = {{0, 0}, {(float)W.width, 0}, {(float)W.width, (float)W.height}, {0, (float)W.height}};
        Mat M = getPerspectiveTransform(quad, dq);
        Mat qm(4, 2, CV_32F);
        for (int i = 0; i < 4; i++) { qm.at<float>(i, 0) = quad[i].x; qm.at<float>(i, 1) = quad[i].y; }
        w.put("in/quad/frame", qm); w.put("M/frame", M);
        warpPerspective(img, o, M, W); w.put("warp/frame", o);
        // blends on the real frame
        Mat roi3 = img(Rect(900, 500, 205, 133)).clone(), bg(133, 205, CV_8UC3, Scalar(40, 80, 120)), aw;
        addWeighted(roi3, 0.25, bg, 0.75, 0, aw); w.put("aw/minimap", aw);
        w.put("in/roi3", roi3);
        w.save(dir + "/frame.bin");
    }
}

static void stress(const std::string& dir) {
    Writer w;
    RNG rng(1000);
    // KleidiCV remap (1 channel) with random maps
    Mat s1 = noise(200, 300, CV_8UC1, 1001);
    w.put("in/s1", s1);
    Mat mx(256, 256, CV_32F), my(256, 256, CV_32F);
    rng.fill(mx, RNG::UNIFORM, -2.0, 302.0);
    rng.fill(my, RNG::UNIFORM, -2.0, 202.0);
    w.put("in/mx", mx); w.put("in/my", my);
    Mat o;
    remap(s1, o, mx, my, INTER_LINEAR, BORDER_CONSTANT, Scalar(0, 0, 0, 255)); w.put("remap/s1", o);
    Mat s3 = noise(200, 300, CV_8UC3, 1002);
    w.put("in/s3", s3);
    remap(s3, o, mx, my, INTER_LINEAR, BORDER_CONSTANT, Scalar()); w.put("remap/s3", o);
    // generic resize paths on larger random images
    Mat c3 = noise(301, 417, CV_8UC3, 1003), c1 = noise(301, 417, CV_8UC1, 1004);
    w.put("in/c3", c3); w.put("in/c1", c1);
    std::vector<Size> sizes = {{200, 150}, {139, 100}, {500, 377}, {833, 602}, {64, 64}, {417, 120}, {100, 301}};
    for (Size sz2 : sizes)
        for (int ip : {INTER_LINEAR, INTER_AREA, INTER_CUBIC, INTER_NEAREST}) {
            resize(c3, o, sz2, 0, 0, ip); w.put(std::string("rs/c3/") + interpName(ip) + "/" + sz(sz2), o);
            resize(c1, o, sz2, 0, 0, ip); w.put(std::string("rs/c1/") + interpName(ip) + "/" + sz(sz2), o);
        }
    // perspective with random quads
    for (int q = 0; q < 12; q++) {
        std::vector<Point2f> src(4), dst = {{0, 0}, {200, 0}, {200, 80}, {0, 80}};
        float cx = rng.uniform(80.f, 220.f), cy = rng.uniform(60.f, 140.f);
        float hw = rng.uniform(30.f, 80.f), hh = rng.uniform(15.f, 50.f);
        src[0] = {cx - hw + rng.uniform(-10.f, 10.f), cy - hh + rng.uniform(-10.f, 10.f)};
        src[1] = {cx + hw + rng.uniform(-10.f, 10.f), cy - hh + rng.uniform(-10.f, 10.f)};
        src[2] = {cx + hw + rng.uniform(-10.f, 10.f), cy + hh + rng.uniform(-10.f, 10.f)};
        src[3] = {cx - hw + rng.uniform(-10.f, 10.f), cy + hh + rng.uniform(-10.f, 10.f)};
        Mat M = getPerspectiveTransform(src, dst);
        Mat qm(4, 2, CV_32F);
        for (int i = 0; i < 4; i++) { qm.at<float>(i, 0) = src[i].x; qm.at<float>(i, 1) = src[i].y; }
        w.put("in/quad/" + std::to_string(q), qm);
        w.put("M/" + std::to_string(q), M);
        warpPerspective(s3, o, M, Size(200, 80)); w.put("warp/" + std::to_string(q), o);
    }
    w.save(dir + "/stress.bin");
}

int main(int argc, char** argv) {
    if (argc < 2) { fprintf(stderr, "usage: gen <dir> [<localdir> <jpg>]\n"); return 2; }
    synthetic(argv[1]);
    if (argc >= 4) { local(argv[2], argv[3]); stress(argv[2]); }
    return 0;
}
