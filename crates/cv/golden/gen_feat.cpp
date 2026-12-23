// Golden generator for the feature functions of hb_cv: goodFeaturesToTrack,
// calcOpticalFlowPyrLK (as hb_klt calls them), SIFT detectAndCompute and FLANN matching
// (as hb_match_flann). Format: see gen.cpp.
//
// Usage: gen_feat <synthetic_out_dir> [<local_out_dir> <keyframe.jpg> [<keyframe2.jpg>]]
#include <opencv2/imgcodecs.hpp>
#include <opencv2/video/tracking.hpp>
#include <opencv2/features2d.hpp>
#include <opencv2/flann.hpp>
#include <cstdlib>
#include <thread>
#include <opencv2/core/hal/hal.hpp>

#include "common.hpp"

static Mat pts2mat(const std::vector<Point2f>& p) {
    Mat m((int)p.size(), 2, CV_32F);
    for (size_t i = 0; i < p.size(); i++) { m.at<float>((int)i, 0) = p[i].x; m.at<float>((int)i, 1) = p[i].y; }
    return p.empty() ? Mat(0, 2, CV_32F) : m;
}

static Mat u8vec(const std::vector<uchar>& v) {
    Mat m((int)v.size(), 1, CV_8U);
    for (size_t i = 0; i < v.size(); i++) m.at<uchar>((int)i) = v[i];
    return v.empty() ? Mat(0, 1, CV_8U) : m;
}

static Mat f32vec(const std::vector<float>& v) {
    Mat m((int)v.size(), 1, CV_32F);
    for (size_t i = 0; i < v.size(); i++) m.at<float>((int)i) = v[i];
    return v.empty() ? Mat(0, 1, CV_32F) : m;
}

// A textured grey image with blobs and edges (corners for GFTT, structure for SIFT).
static Mat texture(int rows, int cols, uint64 seed) {
    Mat s = smooth(rows, cols, CV_8UC1, seed);
    RNG rng(seed + 7);
    for (int k = 0; k < rows * cols / 600; k++) {
        Point c(rng.uniform(0, cols), rng.uniform(0, rows));
        int r = rng.uniform(2, 9);
        int v = rng.uniform(0, 256);
        if (k % 3 == 0)
            rectangle(s, Rect(c.x, c.y, r * 2, r + 3), Scalar(v), -1);
        else
            circle(s, c, r, Scalar(v), -1, LINE_AA);
    }
    return s;
}

// next frame: rotate/scale/shift (sub-pixel) with warpAffine
static Mat moved(const Mat& a, double dx, double dy, double angle, double scale) {
    Mat M = getRotationMatrix2D(Point2f(a.cols / 2.f, a.rows / 2.f), angle, scale);
    M.at<double>(0, 2) += dx;
    M.at<double>(1, 2) += dy;
    Mat b;
    warpAffine(a, b, M, a.size(), INTER_LINEAR, BORDER_REFLECT_101);
    return b;
}

// hb_klt (internal/vision/cvbridge.cpp)
static void klt(Writer& w, const std::string& k, const Mat& a, const Mat& b, int maxCorners, double quality,
                double minDist, int blockSize, int win, int maxLevel, double fbThresh) {
    std::vector<Point2f> p0, p1, p0r;
    goodFeaturesToTrack(a, p0, maxCorners, quality, minDist, noArray(), blockSize);
    w.put("gftt/" + k, pts2mat(p0));
    Mat params = (Mat_<double>(1, 7) << maxCorners, quality, minDist, blockSize, win, maxLevel, fbThresh);
    w.put("kltparams/" + k, params);
    if (p0.size() < 2) return;
    std::vector<uchar> st, st2;
    std::vector<float> err, err2;
    TermCriteria crit(TermCriteria::EPS | TermCriteria::COUNT, 30, 0.01);
    calcOpticalFlowPyrLK(a, b, p0, p1, st, err, Size(win, win), maxLevel, crit);
    calcOpticalFlowPyrLK(b, a, p1, p0r, st2, err2, Size(win, win), maxLevel, crit);
    w.put("lk/fwd/pts/" + k, pts2mat(p1));
    w.put("lk/fwd/st/" + k, u8vec(st));
    w.put("lk/fwd/err/" + k, f32vec(err));
    w.put("lk/bwd/pts/" + k, pts2mat(p0r));
    w.put("lk/bwd/st/" + k, u8vec(st2));
    w.put("lk/bwd/err/" + k, f32vec(err2));
    std::vector<Point2f> pa, pb;
    for (size_t i = 0; i < p0.size() && (int)pa.size() < maxCorners; i++) {
        if (!st[i] || !st2[i]) continue;
        if (cv::norm(p0[i] - p0r[i]) >= fbThresh) continue;
        pa.push_back(p0[i]);
        pb.push_back(p1[i]);
    }
    w.put("klt/a/" + k, pts2mat(pa));
    w.put("klt/b/" + k, pts2mat(pb));
}


static void putSift(Writer& w, const std::string& k, const std::vector<KeyPoint>& kps, const Mat& desc) {
    Mat km((int)kps.size(), 5, CV_32F), ko((int)kps.size(), 1, CV_32S);
    for (size_t i = 0; i < kps.size(); i++) {
        float* q = km.ptr<float>((int)i);
        q[0] = kps[i].pt.x; q[1] = kps[i].pt.y; q[2] = kps[i].size; q[3] = kps[i].angle; q[4] = kps[i].response;
        ko.at<int>((int)i) = kps[i].octave;
    }
    w.put("sift/kp/" + k, kps.empty() ? Mat(0, 5, CV_32F) : km);
    w.put("sift/oct/" + k, kps.empty() ? Mat(0, 1, CV_32S) : ko);
    w.put("sift/desc/" + k, desc.empty() ? Mat(0, 128, CV_32F) : desc);
}

static void siftCase(Writer& w, const std::string& k, const Mat& gray, int nfeatures) {
    Ptr<SIFT> sift = SIFT::create(nfeatures);
    std::vector<KeyPoint> kps;
    Mat desc;
    sift->detectAndCompute(gray, noArray(), kps, desc);
    putSift(w, k, kps, desc);
    w.put("sift/nf/" + k, Mat(1, 1, CV_32S, Scalar(nfeatures)));
}

static void halCases(Writer& w) {
    RNG rng(700);
    for (int len : {1, 2, 3, 4, 5, 7, 8, 9, 37, 64, 81, 289}) {
        Mat x(1, len, CV_32F), y(1, len, CV_32F), e(1, len, CV_32F);
        rng.fill(x, RNG::UNIFORM, -300.0, 300.0);
        rng.fill(y, RNG::UNIFORM, -300.0, 300.0);
        rng.fill(e, RNG::UNIFORM, -25.0, 0.0);
        for (int i = 0; i < len; i += 5) { x.at<float>(i) = std::round(x.at<float>(i)); }
        if (len > 3) { x.at<float>(1) = 0; y.at<float>(1) = 0; x.at<float>(2) = 0; y.at<float>(3) = 0; }
        std::string k = std::to_string(len);
        w.put("hal/x/" + k, x); w.put("hal/y/" + k, y); w.put("hal/e/" + k, e);
        Mat o(1, len, CV_32F);
        cv::hal::fastAtan2(y.ptr<float>(), x.ptr<float>(), o.ptr<float>(), len, true);
        w.put("hal/atan/" + k, o.clone());
        cv::hal::magnitude32f(x.ptr<float>(), y.ptr<float>(), o.ptr<float>(), len);
        w.put("hal/mag/" + k, o.clone());
        cv::hal::exp32f(e.ptr<float>(), o.ptr<float>(), len);
        w.put("hal/exp/" + k, o.clone());
    }
    // wide-range exp (special case path) and Gaussian kernels / blur
    {
        Mat e(1, 64, CV_32F), o(1, 64, CV_32F);
        rng.fill(e, RNG::UNIFORM, -130.0, 100.0);
        e.at<float>(5) = -100.f; e.at<float>(9) = 88.f; e.at<float>(10) = -87.5f; e.at<float>(11) = -95.f;
        w.put("hal/ewide", e);
        cv::hal::exp32f(e.ptr<float>(), o.ptr<float>(), 64);
        w.put("hal/expwide", o);
    }
    double sigma = 1.6;
    std::vector<double> sigs;
    sigs.push_back(std::sqrt(std::max(1.6f * 1.6f - 0.5f * 0.5f * 4, 0.01f)));
    double kk = std::pow(2., 1. / 3);
    for (int i = 1; i < 6; i++) {
        double sp = std::pow(kk, (double)(i - 1)) * sigma, st = sp * kk;
        sigs.push_back(std::sqrt(st * st - sp * sp));
    }
    Mat f = texture(48, 64, 701);
    Mat ff; f.convertTo(ff, CV_32F);
    w.put("blur/in", ff);
    Mat sg((int)sigs.size(), 1, CV_64F);
    for (size_t i = 0; i < sigs.size(); i++) {
        sg.at<double>((int)i) = sigs[i];
        int n = cvRound(sigs[i] * 4 * 2 + 1) | 1;
        w.put("gk/" + std::to_string(i), getGaussianKernel(n, sigs[i], CV_32F));
        Mat o;
        GaussianBlur(ff, o, Size(), sigs[i], sigs[i]);
        w.put("blur/" + std::to_string(i), o);
    }
    w.put("blur/sigma", sg);
}


// hb_match_flann on a fresh thread (fresh cv::theRNG() and FLANN heap pool), a sequence of
// (query, train) pairs per thread: "flann/<case>/<step>/{idx,dist,ia,ib,rng}"
static void flannSeq(Writer& w, const std::string& k, const std::vector<std::pair<Mat, Mat>>& seq, int trees, int checks) {
    std::vector<std::pair<std::string, Mat>> out;
    std::thread th([&]() {
        for (size_t s = 0; s < seq.size(); s++) {
            const Mat& a = seq[s].first;
            const Mat& b = seq[s].second;
            cv::FlannBasedMatcher matcher(cv::makePtr<cv::flann::KDTreeIndexParams>(trees),
                                          cv::makePtr<cv::flann::SearchParams>(checks));
            std::vector<std::vector<cv::DMatch>> knn;
            matcher.knnMatch(a, b, knn, 2);
            Mat idx((int)knn.size(), 2, CV_32S, Scalar(-1)), dist((int)knn.size(), 2, CV_32F, Scalar(-1));
            Mat ia(0, 1, CV_32S), ib(0, 1, CV_32S);
            for (size_t i = 0; i < knn.size(); i++) {
                for (size_t j = 0; j < knn[i].size() && j < 2; j++) {
                    idx.at<int>((int)i, (int)j) = knn[i][j].trainIdx;
                    dist.at<float>((int)i, (int)j) = knn[i][j].distance;
                }
                if (knn[i].size() == 2 && knn[i][0].distance < 0.75 * knn[i][1].distance) {
                    ia.push_back(knn[i][0].queryIdx);
                    ib.push_back(knn[i][0].trainIdx);
                }
            }
            std::string p = "flann/" + k + "/" + std::to_string(s);
            uint64 st = cv::theRNG().state;
            Mat rs(1, 2, CV_32S);
            rs.at<int>(0) = (int)(uint32_t)st; rs.at<int>(1) = (int)(uint32_t)(st >> 32);
            out.push_back({p + "/idx", idx}); out.push_back({p + "/dist", dist});
            out.push_back({p + "/ia", ia}); out.push_back({p + "/ib", ib}); out.push_back({p + "/rng", rs});
        }
    });
    th.join();
    for (auto& o : out) w.put(o.first, o.second);
    Mat prm = (Mat_<int>(1, 3) << trees, checks, (int)seq.size());
    w.put("flannp/" + k, prm);
}

static Mat siftDesc(const Mat& gray, int nf) {
    Ptr<SIFT> sift = SIFT::create(nf);
    std::vector<KeyPoint> kps;
    Mat desc;
    sift->detectAndCompute(gray, noArray(), kps, desc);
    return desc;
}

static void kltSynthetic(Writer& w) {
    struct Img { std::string name; Mat m; };
    std::vector<Img> ims = {{"t37x23", texture(23, 37, 600)}, {"t64x48", texture(48, 64, 601)},
                            {"t101x67", texture(67, 101, 602)}, {"t160x120", texture(120, 160, 603)},
                            {"n33x31", noise(31, 33, CV_8UC1, 604)}};
    for (auto& im : ims) {
        w.put("in/" + im.name, im.m);
        Mat eig;
        if (im.m.cols < 150) {
            cornerMinEigenVal(im.m, eig, 7, 3);
            w.put("eig/" + im.name + "/7", eig);
            cornerMinEigenVal(im.m, eig, 3, 3);
            w.put("eig/" + im.name + "/3", eig);
        }
        Mat pd;
        pyrDown(im.m, pd);
        w.put("pyrdown/" + im.name, pd);
        std::vector<Point2f> p;
        goodFeaturesToTrack(im.m, p, 500, 0.01, 10, noArray(), 7);
        w.put("gftt/" + im.name + "/500/0.01/10/7", pts2mat(p));
        goodFeaturesToTrack(im.m, p, 20, 0.05, 3, noArray(), 3);
        w.put("gftt/" + im.name + "/20/0.05/3/3", pts2mat(p));
        goodFeaturesToTrack(im.m, p, 0, 0.001, 0.5, noArray(), 5);
        w.put("gftt/" + im.name + "/0/0.001/0.5/5", pts2mat(p));
    }
    // KLT on moved textures
    Mat a = texture(150, 200, 610);
    w.put("in/a200x150", a);
    struct Mv { std::string k; double dx, dy, ang, sc; int win, lvl; };
    std::vector<Mv> mvs = {{"shift", 2.3, -1.7, 0, 1, 21, 4}, {"rot", 0.4, 0.9, 2.5, 1.02, 21, 4},
                           {"big", 9.6, 6.2, 0, 1, 21, 4}, {"w15", 1.1, 0.3, 1, 1, 15, 2},
                           {"lvl0", 0.6, -0.4, 0, 1, 21, 0}};
    for (auto& m : mvs) {
        Mat b = moved(a, m.dx, m.dy, m.ang, m.sc);
        w.put("in/b/" + m.k, b);
        klt(w, m.k, a, b, 500, 0.01, 10, 7, m.win, m.lvl, 1.0);
    }
    // LK with explicit points (incl. border and outside points)
    {
        Mat b = moved(a, 3.2, 2.1, 1.5, 1.0);
        w.put("in/b/pts", b);
        RNG rng(611);
        std::vector<Point2f> p0;
        for (int i = 0; i < 120; i++) p0.push_back(Point2f(rng.uniform(-15.f, 215.f), rng.uniform(-15.f, 165.f)));
        p0.push_back(Point2f(0, 0)); p0.push_back(Point2f(199.5f, 149.5f)); p0.push_back(Point2f(-30, 10));
        w.put("lk/pts/in", pts2mat(p0));
        std::vector<Point2f> p1;
        std::vector<uchar> st;
        std::vector<float> err;
        TermCriteria crit(TermCriteria::EPS | TermCriteria::COUNT, 30, 0.01);
        calcOpticalFlowPyrLK(a, b, p0, p1, st, err, Size(21, 21), 3, crit);
        w.put("lk/pts/out", pts2mat(p1)); w.put("lk/pts/st", u8vec(st)); w.put("lk/pts/err", f32vec(err));
    }
}

static void kltLocal(Writer& w, const Mat& img) {
    // as keyframes/tracker: INTER_AREA to 640x360, then grey
    Mat small, gray;
    resize(img, small, Size(640, 360), 0, 0, INTER_AREA);
    cvtColor(small, gray, COLOR_BGR2GRAY);
    w.put("in/gray640", gray);
    Mat eig;
    cornerMinEigenVal(gray, eig, 7, 3);
    w.put("eig/gray640/7", eig);
    struct Mv { std::string k; double dx, dy, ang, sc; };
    std::vector<Mv> mvs = {{"pan", 4.3, 0.6, 0, 1}, {"zoom", -1.2, 0.8, 0.3, 1.015}, {"fast", 14.5, -3.1, 0.8, 1.0}};
    for (auto& m : mvs) {
        Mat b = moved(gray, m.dx, m.dy, m.ang, m.sc);
        w.put("in/b/" + m.k, b);
        klt(w, m.k, gray, b, 500, 0.01, 10, 7, 21, 4, 1.0);
    }
}

int main(int argc, char** argv) {
    if (argc < 2) { fprintf(stderr, "usage: gen_feat <dir> [<localdir> <jpg> [<jpg2>]]\n"); return 2; }
    {
        Writer w;
        kltSynthetic(w);
        w.save(std::string(argv[1]) + "/klt.bin");
    }
    {
        Writer w;
        halCases(w);
        Mat a = texture(120, 160, 720), b = moved(a, 3.7, -2.2, 4.0, 1.03);
        Mat c = noise(61, 83, CV_8UC1, 721);
        w.put("in/sa", a); w.put("in/sb", b); w.put("in/sc", c);
        {
            // intermediate stages of SIFT on "sc" (createInitialImage, pyramid)
            Mat gf, dbl(c.rows * 2, c.cols * 2, CV_32F), base;
            c.convertTo(gf, CV_32F);
            // SIFT::create() defaults to enable_precise_upscale = false: INTER_LINEAR resize
            resize(gf, dbl, Size(gf.cols * 2, gf.rows * 2), 0, 0, INTER_LINEAR);

            volatile float vs = 1.6f;  // runtime value: contracted like in SIFT (fma)
            float s16 = vs;
            float sd = sqrtf(std::max(s16 * s16 - 0.5f * 0.5f * 4, 0.01f));
            GaussianBlur(dbl, base, Size(), sd, sd);
            w.put("stage/base", base);
            std::vector<double> sig(6);
            sig[0] = 1.6;
            double kk = std::pow(2., 1. / 3);
            for (int i = 1; i < 6; i++) {
                double sp = std::pow(kk, (double)(i - 1)) * 1.6, st = sp * kk;
                sig[i] = std::sqrt(st * st - sp * sp);
            }
            int nOct = cvRound(std::log((double)std::min(base.cols, base.rows)) / std::log(2.) - 2) + 1;
            std::vector<Mat> pyr;
            for (int o = 0; o < nOct; o++)
                for (int i = 0; i < 6; i++) {
                    Mat d;
                    if (o == 0 && i == 0) d = base;
                    else if (i == 0) { const Mat& s = pyr[(o - 1) * 6 + 3]; resize(s, d, Size(s.cols / 2, s.rows / 2), 0, 0, INTER_NEAREST); }
                    else GaussianBlur(pyr[o * 6 + i - 1], d, Size(), sig[i], sig[i]);
                    pyr.push_back(d);
                    if (o >= nOct - 2) w.put("stage/pyr/" + std::to_string(o * 6 + i), d);  // small octaves only
                }
        }
        siftCase(w, "sa/0", a, 0);
        siftCase(w, "sa/40", a, 40);
        siftCase(w, "sb/0", b, 0);
        siftCase(w, "sc/0", c, 0);
        siftCase(w, "sc/25", c, 25);
        w.save(std::string(argv[1]) + "/sift.bin");
        Writer wf;
        Mat da = siftDesc(a, 0), db = siftDesc(b, 0), dc = siftDesc(c, 0);
        wf.put("desc/a", da); wf.put("desc/b", db); wf.put("desc/c", dc);
        flannSeq(wf, "ab", {{da, db}}, 5, 64);
        flannSeq(wf, "ba", {{db, da}}, 5, 64);
        flannSeq(wf, "seq", {{da, db}, {db, da}, {dc, da}, {da, dc}, {da, db}, {db, dc}}, 5, 64);
        flannSeq(wf, "ab4x32", {{da, db}}, 4, 32);
        wf.save(std::string(argv[1]) + "/flann.bin");
    }
    if (argc >= 4) {
        Mat img = imread(argv[3], IMREAD_COLOR);
        if (img.empty()) { fprintf(stderr, "cannot read %s\n", argv[3]); return 1; }
        Writer w;
        kltLocal(w, img);
        w.save(std::string(argv[2]) + "/klt_frame.bin");
        Writer ws;
        Mat g1;
        cvtColor(img, g1, COLOR_BGR2GRAY);
        ws.put("in/f1", g1);
        siftCase(ws, "f1/2000", g1, 2000);
        siftCase(ws, "f1/4000", g1, 4000);
        if (argc >= 5) {
            Mat img2 = imread(argv[4], IMREAD_COLOR), g2;
            cvtColor(img2, g2, COLOR_BGR2GRAY);
            ws.put("in/f2", g2);
            siftCase(ws, "f2/2000", g2, 2000);
        }
        ws.save(std::string(argv[2]) + "/sift_frame.bin");
        if (argc >= 5) {
            Writer wf;
            Mat img2 = imread(argv[4], IMREAD_COLOR), g2;
            cvtColor(img2, g2, COLOR_BGR2GRAY);
            Mat d1 = siftDesc(g1, 2000), d2 = siftDesc(g2, 2000), d4 = siftDesc(g1, 4000);
            wf.put("desc/f1", d1); wf.put("desc/f2", d2); wf.put("desc/f1x", d4);
            flannSeq(wf, "f12", {{d1, d2}}, 5, 64);
            flannSeq(wf, "fseq", {{d2, d1}, {d1, d2}, {d4, d2}, {d1, d4}}, 5, 64);
            wf.save(std::string(argv[2]) + "/flann_frame.bin");
        }
    }
    return 0;
}
