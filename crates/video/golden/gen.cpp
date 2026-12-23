// Golden generator for hb_video: records what cv::VideoCapture (OpenCV 4.13, built with
// WITH_AVFOUNDATION=ON / WITH_FFMPEG=OFF, as linked by the Go tool) returns for a fixed
// script of operations on a real video.
//
//   gen <video> <out_dir> <prefix> [full]
//
// Writes <out_dir>/<prefix>.ops (one line per operation, key=value) and raw BGR frames
// <out_dir>/<prefix>_<n>.bgr for selected reads. With "full", also <prefix>.seq: a grab-only
// pass over the whole video (POS_MSEC / POS_FRAMES per grab).
//
// The Rust test (tests/golden.rs) replays the same script against hb_video::Capture and
// compares every line. Frames are compared by FNV-1a 64 hash; raw frames give the
// per-pixel difference when a hash differs. Never commit the output (video of minors).
#include <opencv2/opencv.hpp>

#include <cmath>
#include <cstdio>
#include <cstdint>
#include <string>
#include <vector>

static uint64_t fnv(const cv::Mat& m) {
    uint64_t h = 1469598103934665603ULL;
    cv::Mat c = m.isContinuous() ? m : m.clone();
    const uint8_t* p = c.data;
    size_t n = c.total() * c.elemSize();
    for (size_t i = 0; i < n; i++) {
        h ^= p[i];
        h *= 1099511628211ULL;
    }
    return h;
}

struct Rec {
    FILE* f;
    std::string dir, prefix;
    int raws = 0;
    cv::VideoCapture* cap;

    void props() {
        fprintf(f, " msec=%.17g pos=%.17g", cap->get(cv::CAP_PROP_POS_MSEC), cap->get(cv::CAP_PROP_POS_FRAMES));
    }
    void frame(const cv::Mat& m, bool raw) {
        fprintf(f, " w=%d h=%d c=%d hash=%016llx", m.cols, m.rows, m.channels(), (unsigned long long)fnv(m));
        if (raw && !m.empty()) {
            std::string name = prefix + "_" + std::to_string(raws++) + ".bgr";
            FILE* r = fopen((dir + "/" + name).c_str(), "wb");
            cv::Mat c = m.isContinuous() ? m : m.clone();
            fwrite(c.data, 1, c.total() * c.elemSize(), r);
            fclose(r);
            fprintf(f, " raw=%s", name.c_str());
        }
    }
    void read(bool raw = false) {
        cv::Mat m;
        bool ok = cap->read(m);
        fprintf(f, "op=read ok=%d", ok ? 1 : 0);
        props();
        frame(m, raw);
        fprintf(f, "\n");
    }
    void grab() {
        bool ok = cap->grab();
        fprintf(f, "op=grab ok=%d", ok ? 1 : 0);
        props();
        fprintf(f, "\n");
    }
    void retrieve(bool raw = false) {
        cv::Mat m;
        bool ok = cap->retrieve(m);
        fprintf(f, "op=retrieve ok=%d", ok ? 1 : 0);
        props();
        frame(m, raw);
        fprintf(f, "\n");
    }
    void set(int prop, double v) {
        bool ok = cap->set(prop, v);
        fprintf(f, "op=set prop=%d val=%.17g ok=%d", prop, v, ok ? 1 : 0);
        props();
        fprintf(f, "\n");
    }
    void get() {
        fprintf(f, "op=get fps=%.17g count=%.17g width=%.17g height=%.17g", cap->get(cv::CAP_PROP_FPS),
                cap->get(cv::CAP_PROP_FRAME_COUNT), cap->get(cv::CAP_PROP_FRAME_WIDTH),
                cap->get(cv::CAP_PROP_FRAME_HEIGHT));
        props();
        fprintf(f, "\n");
    }
    // Go Reader.readAtTime (internal/vision/video.go), result only.
    void readAtTime(int frame, double t) {
        cv::Mat img;
        bool ok = false;
        double ft = 0;
        if (t < 0.5) {
            cap->set(cv::CAP_PROP_POS_FRAMES, 0);
        } else {
            cap->set(cv::CAP_PROP_POS_MSEC, (t - 0.5) * 1000);
            if (!cap->read(img)) goto done;
        }
        for (int i = 0; i < 120; i++) {
            if (!cap->read(img) || img.empty()) goto done;
            ft = cap->get(cv::CAP_PROP_POS_MSEC) / 1000;
            if (std::fabs(ft - t) < 0.002) {
                ok = true;
                goto done;
            }
            if (ft > t + 0.002) break;
        }
    done:
        fprintf(f, "op=readattime frame=%d t=%.17g ok=%d", frame, t, ok ? 1 : 0);
        if (ok) {
            fprintf(f, " ft=%.17g", ft);
            frame_(img);
        }
        fprintf(f, "\n");
    }
    void frame_(const cv::Mat& m) { frame(m, false); }
};

int main(int argc, char** argv) {
    if (argc < 4) {
        fprintf(stderr, "usage: gen <video> <out_dir> <prefix> [full]\n");
        return 2;
    }
    std::string video = argv[1];
    bool full = argc > 4 && std::string(argv[4]) == "full";
    cv::VideoCapture cap(video);  // CAP_ANY like the Go bridge (hb_cap_open)
    if (!cap.isOpened()) {
        fprintf(stderr, "cannot open %s\n", video.c_str());
        return 1;
    }
    fprintf(stderr, "backend: %s\n", cap.getBackendName().c_str());
    Rec r{fopen((std::string(argv[2]) + "/" + argv[3] + ".ops").c_str(), "w"), argv[2], argv[3], 0, &cap};
    r.get();
    double count = cap.get(cv::CAP_PROP_FRAME_COUNT);
    double fps = cap.get(cv::CAP_PROP_FPS);
    double durMs = count / fps * 1000;

    // Sequential start: read, grab/retrieve mix (Reader.Frames grabs, retrieves some).
    for (int i = 0; i < 40; i++) r.read(i == 0 || i == 1 || i == 39);
    for (int i = 0; i < 20; i++) {
        r.grab();
        if (i % 3 == 0) r.retrieve(i == 9);
    }
    r.retrieve();  // twice on the same grab
    r.get();

    // Seeks by frame number (Reader.ReadAt without frame times, FrameSource.Get).
    std::vector<double> frames = {0, 1, 2, 29, 30, 31, 300, 1740, 3486, 8867, std::round(900 * fps),
                                  std::floor(count / 2), count - 40, count - 3, count - 1, count, count + 100};
    for (double fr : frames) {
        if (fr < 0) continue;
        r.set(cv::CAP_PROP_POS_FRAMES, fr);
        r.get();
        for (int i = 0; i < 4; i++) r.read(i == 0 && fr > 0 && fr < count);
    }
    // Fractional frame number (CMTimeMake truncates).
    r.set(cv::CAP_PROP_POS_FRAMES, 1740.7);
    r.read();

    // Seeks by time (Reader.readAtTime).
    std::vector<double> msecs = {0, 10, 43.9, 44, 500, 1000.5, 58033.3, 116200, 299999.9, 900000, 900033.36,
                                 durMs / 2, durMs - 2000, durMs - 10, durMs + 5000};
    for (double ms : msecs) {
        r.set(cv::CAP_PROP_POS_MSEC, ms);
        r.get();
        for (int i = 0; i < 4; i++) r.read(i == 1 && ms > 0 && ms < durMs - 1000);
    }

    // Go readAtTime on frame times from poses.csv (passed via HB_TIMES="frame:t,frame:t").
    if (const char* ts = getenv("HB_TIMES")) {
        std::string s = ts;
        size_t p = 0;
        while (p < s.size()) {
            size_t q = s.find(',', p);
            if (q == std::string::npos) q = s.size();
            std::string item = s.substr(p, q - p);
            size_t c = item.find(':');
            r.readAtTime(std::stoi(item.substr(0, c)), std::stod(item.substr(c + 1)));
            p = q + 1;
        }
    }

    // Sequential to the end from near the end.
    r.set(cv::CAP_PROP_POS_FRAMES, count - 5);
    for (int i = 0; i < 12; i++) r.read();
    r.grab();
    r.retrieve();
    r.get();
    fclose(r.f);

    if (full) {
        cv::VideoCapture c2(video);
        FILE* f = fopen((std::string(argv[2]) + "/" + argv[3] + ".seq").c_str(), "w");
        int n = 0;
        while (true) {
            bool ok = c2.grab();
            fprintf(f, "%d %.17g %.17g\n", ok ? 1 : 0, c2.get(cv::CAP_PROP_POS_MSEC), c2.get(cv::CAP_PROP_POS_FRAMES));
            if (!ok) break;
            n++;
        }
        fclose(f);
        fprintf(stderr, "full pass: %d frames\n", n);
    }
    return 0;
}
