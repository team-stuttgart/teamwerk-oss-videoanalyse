// Shared helpers of the hb_cv golden generators (gen.cpp, gen_draw.cpp, gen_feat.cpp).
// File format: see gen.cpp.
#pragma once
#include <opencv2/core.hpp>
#include <opencv2/imgproc.hpp>
#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <string>
#include <vector>

using namespace cv;

struct Writer {
    std::vector<std::pair<std::string, Mat>> items;
    void put(const std::string& name, const Mat& m) {
        Mat c = m.clone(); // always copy: callers reuse output Mats
        items.push_back({name, c});
    }
    void save(const std::string& path) {
        FILE* f = fopen(path.c_str(), "wb");
        if (!f) { perror(path.c_str()); exit(1); }
        fwrite("HBG1", 1, 4, f);
        uint32_t n = items.size();
        fwrite(&n, 4, 1, f);
        for (auto& it : items) {
            uint16_t l = it.first.size();
            fwrite(&l, 2, 1, f);
            fwrite(it.first.data(), 1, l, f);
            const Mat& m = it.second;
            int32_t hdr[4];
            hdr[0] = m.depth();
            if (m.dims > 2) { // blob: flatten to rows=1
                hdr[1] = 1; hdr[2] = (int)m.total(); hdr[3] = 1;
            } else {
                hdr[1] = m.rows; hdr[2] = m.cols; hdr[3] = m.channels();
            }
            fwrite(hdr, 4, 4, f);
            fwrite(m.data, 1, m.total() * m.elemSize(), f);
        }
        fclose(f);
        printf("%s: %zu items\n", path.c_str(), items.size());
    }
};

static Mat noise(int rows, int cols, int type, uint64 seed) {
    RNG rng(seed);
    Mat m(rows, cols, type);
    if (CV_MAT_DEPTH(type) == CV_8U) rng.fill(m, RNG::UNIFORM, 0, 256);
    else rng.fill(m, RNG::UNIFORM, -10.0, 300.0);
    return m;
}

static Mat smooth(int rows, int cols, int type, uint64 seed) {
    Mat n = noise(rows, cols, type, seed);
    Mat s;
    GaussianBlur(n, s, Size(0, 0), 2.5);
    // stretch contrast so thresholds/blobs are interesting
    Mat out;
    normalize(s, out, 0, 255, NORM_MINMAX);
    return out;
}

static Mat gradient(int rows, int cols, int cn) {
    Mat m(rows, cols, CV_8UC(cn));
    for (int y = 0; y < rows; y++)
        for (int x = 0; x < cols; x++)
            for (int c = 0; c < cn; c++)
                m.ptr<uchar>(y)[x * cn + c] = (uchar)((x * 7 + y * 3 + c * 50 + (x * y) % 13) & 255);
    return m;
}

