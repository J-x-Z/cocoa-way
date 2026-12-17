/* Aether Core compiler output. */
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
typedef struct {} a0_unit;
static int64_t a0_sdiv(int64_t a,int64_t b,unsigned bits,int rem){if(!b)__builtin_trap();int64_t m=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(a==m&&b==-1)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_udiv(uint64_t a,uint64_t b,unsigned bits,int rem){(void)bits;if(!b)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_ftou(double x,unsigned bits){if(!(x>0.0))return 0;double lim=bits==64?18446744073709551616.0:(double)(UINT64_C(1)<<bits);if(x>=lim)return bits==64?UINT64_MAX:((UINT64_C(1)<<bits)-1);return (uint64_t)x;}
static int64_t a0_ftos(double x,unsigned bits){if(x!=x)return 0;double lim=bits==64?9223372036854775808.0:(double)(UINT64_C(1)<<(bits-1));int64_t min=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(x<=-lim)return min;if(x>=lim)return bits==64?INT64_MAX:-min-1;return (int64_t)x;}
typedef struct a0_s7438 a0_s7438;
typedef struct a0_s7437 a0_s7437;
typedef struct a0_s7436 a0_s7436;
typedef struct a0_s7435 a0_s7435;
typedef struct a0_s7434 a0_s7434;
typedef struct a0_s7433 a0_s7433;
typedef struct a0_s7423 a0_s7423;
typedef struct a0_s7422 a0_s7422;
typedef struct a0_s7410 a0_s7410;
typedef struct a0_s7409 a0_s7409;
typedef struct a0_s7408 a0_s7408;
typedef struct a0_s7407 a0_s7407;
typedef struct a0_s7406 a0_s7406;
typedef struct a0_s7405 a0_s7405;
typedef struct a0_s7404 a0_s7404;
typedef struct a0_s7403 a0_s7403;
typedef struct a0_s7402 a0_s7402;
typedef struct a0_s7401 a0_s7401;
typedef struct a0_s7400 a0_s7400;
typedef struct a0_s7399 a0_s7399;
typedef struct a0_s7398 a0_s7398;
typedef struct a0_s7397 a0_s7397;
typedef struct a0_s7392 a0_s7392;
typedef struct a0_s7391 a0_s7391;
typedef struct a0_s7390 a0_s7390;
typedef struct a0_s7389 a0_s7389;
typedef struct a0_a7383 a0_a7383;
typedef struct a0_a7361 a0_a7361;
typedef struct a0_a7327 a0_a7327;
typedef struct a0_a7318 a0_a7318;
typedef struct a0_a7316 a0_a7316;
typedef struct a0_a7314 a0_a7314;
typedef struct a0_s6038 a0_s6038;
typedef struct a0_s6033 a0_s6033;
typedef struct a0_s6027 a0_s6027;
typedef struct a0_s5400 a0_s5400;
typedef struct a0_s5392 a0_s5392;
typedef struct a0_s4634 a0_s4634;
typedef struct a0_s4539 a0_s4539;
typedef struct a0_s4079 a0_s4079;
typedef struct a0_s3179 a0_s3179;
typedef struct a0_s2805 a0_s2805;
typedef struct a0_s2628 a0_s2628;
typedef struct a0_s2618 a0_s2618;
typedef struct a0_s2419 a0_s2419;
typedef struct a0_s2224 a0_s2224;
typedef struct a0_s2177 a0_s2177;
typedef struct a0_s2168 a0_s2168;
typedef struct a0_s2157 a0_s2157;
typedef struct a0_s2151 a0_s2151;
typedef struct a0_s2149 a0_s2149;
typedef struct a0_s2146 a0_s2146;
typedef struct a0_s2140 a0_s2140;
typedef struct a0_s1938 a0_s1938;
typedef struct a0_s1801 a0_s1801;
typedef struct a0_s1797 a0_s1797;
typedef struct a0_s1794 a0_s1794;
typedef struct a0_s1788 a0_s1788;
typedef struct a0_s1409 a0_s1409;
typedef struct a0_s1401 a0_s1401;
typedef struct a0_s1223 a0_s1223;
typedef struct a0_s907 a0_s907;
typedef struct a0_s892 a0_s892;
typedef struct a0_s685 a0_s685;
struct a0_s7438 {
int32_t a0_m7381;
};
struct a0_s1401 {
uint8_t* a0_m1403;
uint64_t a0_m1404;
uint64_t a0_m1405;
bool a0_m1406;
};
struct a0_s1797 {
a0_s1788* a0_m7322;
uint64_t a0_m7324;
uint64_t a0_m7325;
};
struct a0_s1794 {
a0_s1401 a0_m1796;
a0_s1797 a0_m1798;
};
struct a0_s7437 {
a0_s1794 a0_m7379;
};
struct a0_s7436 {
int32_t a0_m7377;
};
struct a0_s7435 {
a0_s1401 a0_m7375;
};
struct a0_s7434 {
int32_t a0_m7373;
};
struct a0_s7433 {
uint8_t* a0_m7371;
};
struct a0_s7423 {
int32_t a0_m7369;
};
struct a0_a7327 { uint64_t data[63]; };
struct a0_s892 {
a0_a7327 a0_m896;
uint32_t a0_m897;
};
struct a0_s7422 {
a0_s892 a0_m7367;
};
struct a0_s7410 {
int32_t a0_m7365;
};
struct a0_s7409 {
double a0_m7363;
};
struct a0_s7408 {
int32_t a0_m7359;
};
struct a0_s7407 {
a0_s2151* a0_m7357;
};
struct a0_s7406 {
int32_t a0_m7355;
};
struct a0_s7405 {
a0_s2146* a0_m7353;
};
struct a0_s7404 {
int32_t a0_m7351;
};
struct a0_s7403 {
a0_s2618* a0_m7349;
};
struct a0_s7402 {
int32_t a0_m7347;
};
struct a0_s7401 {
a0_s2168* a0_m7345;
};
struct a0_s7400 {
int32_t a0_m7343;
};
struct a0_s7399 {
a0_s2157* a0_m7341;
};
struct a0_s7398 {
int32_t a0_m7339;
};
struct a0_s7397 {
uint64_t a0_m7337;
};
struct a0_s7392 {
int32_t a0_m7335;
};
struct a0_a7316 { double data[6]; };
struct a0_a7318 { double data[12]; };
struct a0_s4539 {
uint32_t a0_m4541;
double a0_m4542;
a0_a7316 a0_m4545;
a0_a7316 a0_m4548;
a0_a7316 a0_m4551;
a0_a7318 a0_m4554;
};
struct a0_s7391 {
a0_s4539 a0_m7333;
};
struct a0_s7390 {
int32_t a0_m7331;
};
struct a0_s7389 {
a0_unit a0_m7329;
};
struct a0_a7383 { float data[18334]; };
struct a0_s685 {
double a0_m688;
double a0_m689;
};
struct a0_a7361 { a0_s685 data[4]; };
struct a0_a7314 { double data[31]; };
struct a0_s6038 {
double a0_m6040;
double a0_m6041;
double a0_m6042;
};
struct a0_s6033 {
double a0_m6035;
double a0_m6036;
double a0_m6037;
};
struct a0_s6027 {
uint8_t* a0_m6029;
uint32_t a0_m6030;
double a0_m6031;
double a0_m6032;
};
struct a0_s5400 {
double a0_m5402;
double a0_m5403;
};
struct a0_s5392 {
a0_a7314 a0_m5396;
a0_a7314 a0_m5399;
};
struct a0_s4634 { uint32_t tag; union {
a0_s7391 v0;
a0_s7392 v1;
} payload; };
struct a0_s4079 { uint32_t tag; union {
a0_s7409 v0;
a0_s7410 v1;
} payload; };
struct a0_s3179 { uint32_t tag; union {
a0_s7407 v0;
a0_s7408 v1;
} payload; };
struct a0_s2805 { uint32_t tag; union {
a0_s7405 v0;
a0_s7406 v1;
} payload; };
struct a0_s2628 { uint32_t tag; union {
a0_s7403 v0;
a0_s7404 v1;
} payload; };
struct a0_s2618 {
a0_s2157* a0_m2620;
uint64_t a0_m2621;
void* a0_m2622;
};
struct a0_s2419 { uint32_t tag; union {
a0_s7401 v0;
a0_s7402 v1;
} payload; };
struct a0_s2224 { uint32_t tag; union {
a0_s7399 v0;
a0_s7400 v1;
} payload; };
struct a0_s2177 { uint32_t tag; union {
a0_s7397 v0;
a0_s7398 v1;
} payload; };
struct a0_s2168 {
a0_s2151* a0_m2171;
a0_s2157* a0_m2173;
uint64_t a0_m2174;
};
struct a0_s2157 {
uint64_t a0_m2159;
uint64_t a0_m2160;
uint32_t a0_m2161;
uint32_t a0_m2162;
uint64_t a0_m2163;
uint64_t a0_m2164;
uint64_t a0_m2165;
bool a0_m2166;
uint64_t a0_m2167;
};
struct a0_s2151 {
uint32_t a0_m2153;
uint64_t a0_m2154;
a0_s685* a0_m2156;
};
struct a0_s2149 {
a0_s2140* a0_m7319;
uint64_t a0_m7320;
uint64_t a0_m7321;
};
struct a0_s2146 {
uint32_t a0_m2148;
a0_s2149 a0_m2150;
};
struct a0_s2140 {
int32_t a0_m2142;
uint32_t a0_m2143;
uint32_t a0_m2144;
double a0_m2145;
};
struct a0_s1938 { uint32_t tag; union {
a0_s7389 v0;
a0_s7390 v1;
} payload; };
struct a0_s1801 { uint32_t tag; union {
a0_s7437 v0;
a0_s7438 v1;
} payload; };
struct a0_s1788 {
uint8_t* a0_m1790;
uint64_t a0_m1791;
uint64_t a0_m1792;
uint64_t a0_m1793;
};
struct a0_s1409 { uint32_t tag; union {
a0_s7435 v0;
a0_s7436 v1;
} payload; };
struct a0_s1223 { uint32_t tag; union {
a0_s7433 v0;
a0_s7434 v1;
} payload; };
struct a0_s907 { uint32_t tag; union {
a0_s7422 v0;
a0_s7423 v1;
} payload; };
static double const a0_c4538 = 0x1.921fb54442d18p+2;
static int32_t const a0_c2103 = (int32_t)1ULL;
static int32_t const a0_c2105 = (int32_t)2ULL;
static int32_t const a0_c2107 = (int32_t)3ULL;
static int32_t const a0_c2109 = (int32_t)4ULL;
static int32_t const a0_c2111 = (int32_t)5ULL;
static int32_t const a0_c2113 = (int32_t)6ULL;
static int32_t const a0_c2115 = (int32_t)7ULL;
static int32_t const a0_c2117 = (int32_t)8ULL;
static int32_t const a0_c2119 = (int32_t)9ULL;
static int32_t const a0_c2121 = (int32_t)10ULL;
static int32_t const a0_c2123 = (int32_t)1ULL;
static int32_t const a0_c2125 = (int32_t)2ULL;
static int32_t const a0_c2127 = (int32_t)3ULL;
static int32_t const a0_c2129 = (int32_t)4ULL;
static int32_t const a0_c2131 = (int32_t)19ULL;
static int32_t const a0_c2133 = (int32_t)25ULL;
static int32_t const a0_c2135 = (int32_t)26ULL;
static int32_t const a0_c2137 = (int32_t)27ULL;
static uint64_t const a0_c2139 = (uint64_t)1073741824ULL;
static int32_t const a0_c1099 = (int32_t)1ULL;
static int32_t const a0_c1101 = (int32_t)2ULL;
static int32_t const a0_c1103 = (int32_t)3ULL;
static int32_t const a0_c1105 = (int32_t)4ULL;
static uint32_t const a0_c5017 = (uint32_t)3ULL;
static uint32_t const a0_c5019 = (uint32_t)96ULL;
static uint32_t const a0_c5027 = (uint32_t)582ULL;
static double const a0_c5205 = 0x1p-1;
static double const a0_c5207 = 0x1.6147ae147ae14p+0;
static double const a0_c5209 = 0x1.4cccccccccccdp-1;
int32_t cw_glass_frame(double a0_v7164,float* a0_v7165,uint32_t a0_v7166);
int32_t cw_opening_frame(double a0_v7210,uint8_t* a0_v7211,uint32_t a0_v7212,uint32_t a0_v7213,double* a0_v7214);
extern double sin(double a0_v4532);
extern double cos(double a0_v4534);
extern double sqrt(double a0_v4536);
static double a0_f4555(double a0_v4556,double a0_v4557,double a0_v4558);
static double a0_f4576(double a0_v4577);
static a0_s1938 a0_f4595(a0_s2151* a0_v4596,int32_t a0_v4597,uint32_t a0_v4598,uint32_t a0_v4599,double a0_v4600);
static a0_s4634 a0_f4628(a0_s2151* a0_v4629,double a0_v4630,double a0_v4631,double a0_v4632,double a0_v4633);
static a0_s4634 a0_f4971(uint32_t a0_v4972,double a0_v4973,double a0_v4974,double a0_v4975,double a0_v4976);
extern void free(void* a0_v2097);
extern double sin(double a0_v2099);
extern double cos(double a0_v2101);
static a0_s2177 a0_f2175(uint32_t a0_v2176);
static a0_s2224 a0_f2220(uint64_t a0_v2221,uint32_t a0_v2222,uint64_t a0_v2223);
static a0_s2224 a0_f2262(uint64_t a0_v2263,uint32_t a0_v2264,uint64_t a0_v2265);
static a0_s2224 a0_f2291(uint64_t a0_v2292,uint32_t a0_v2293,uint64_t a0_v2294);
static void a0_f2378(a0_s2157* a0_v2379);
static a0_s2419 a0_f2415(a0_s2157* a0_v2416,uint32_t a0_v2417);
static void a0_f2532(a0_s2168* a0_v2533);
static void a0_f2563(a0_s2157* a0_v2564,uint64_t a0_v2565);
static void a0_f2591(a0_s2157* a0_v2592,uint64_t a0_v2593);
static a0_s2628 a0_f2623(a0_s2157* a0_v2624,uint32_t a0_v2625,uint64_t a0_v2626);
static void a0_f2740(a0_s2618* a0_v2741);
static a0_s2419 a0_f2767(a0_s2146* a0_v2769,a0_s2157* a0_v2770);
static a0_s2805 a0_f2803(uint32_t a0_v2804);
static void a0_f2849(a0_s2146* a0_v2850);
static bool a0_f2871(int32_t a0_v2872);
static bool a0_f2882(double a0_v2883);
static bool a0_f2894(uint32_t a0_v2895,a0_s2140 a0_v2896);
static bool a0_f2952(a0_s2146* a0_v2953);
static int32_t a0_f3009(a0_s2146* a0_v3010,int32_t a0_v3011,uint32_t a0_v3012,uint32_t a0_v3013,double a0_v3014);
static int32_t a0_f3058(a0_s2146* a0_v3059,uint64_t a0_v3060,double a0_v3061);
static bool a0_f3115(a0_s2146* a0_v3116);
static void a0_f3156(a0_s2151* a0_v3157);
static a0_s3179 a0_f3176(uint32_t a0_v3177,uint32_t a0_v3178);
static a0_s3179 a0_f3211(uint32_t a0_v3212);
static a0_a7361 a0_f3319(a0_s2140 a0_v3320);
static void a0_f3539(a0_s2151* a0_v3540,a0_s2140 a0_v3541,uint64_t a0_v3542,uint64_t a0_v3543);
static void a0_f3788(a0_s2151* a0_v3789,a0_s2146* a0_v3790,uint64_t a0_v3791,double a0_v3792);
static bool a0_f3870(a0_s2151* a0_v3871);
static int32_t a0_f3923(a0_s2151* a0_v3924,a0_s2140 a0_v3925);
static int32_t a0_f3951(a0_s2151* a0_v3952,a0_s2140 a0_v3953,uint64_t a0_v3954,uint64_t a0_v3955);
static a0_s3179 a0_f4019(a0_s2146* a0_v4020,uint32_t a0_v4021,uint64_t a0_v4022,double a0_v4023);
static a0_s3179 a0_f4053(a0_s2146* a0_v4054,uint32_t a0_v4055);
static a0_s4079 a0_f4076(a0_s2151* a0_v4077,uint64_t a0_v4078);
static a0_s1938 a0_f4115(a0_s2151* a0_v4116,uint32_t* a0_v4117,uint32_t a0_v4118,double* a0_v4119,uint64_t a0_v4120);
static a0_s4079 a0_f4174(a0_s2151* a0_v4175,uint32_t a0_v4176,int32_t a0_v4177);
static a0_s4079 a0_f4318(a0_s2146* a0_v4319,uint64_t a0_v4320,uint32_t a0_v4321,int32_t a0_v4322,uint32_t a0_v4323);
static a0_s2805 a0_f4420(a0_s2146* a0_v4421,uint64_t a0_v4422,double a0_v4423);
extern void* malloc(uint64_t a0_v72);
extern void* realloc(void* a0_v75,uint64_t a0_v76);
extern void free(void* a0_v78);
extern void* memcpy(void* a0_v80,void* a0_v81,uint64_t a0_v82);
static uint64_t a0_f147(uint64_t a0_v148,uint64_t a0_v149);
static a0_s685 a0_f690(double a0_v691,double a0_v692);
static a0_s685 a0_f700(a0_s685 a0_v701,a0_s685 a0_v702);
static a0_s685 a0_f729(a0_s685 a0_v730,a0_s685 a0_v731);
static a0_s685 a0_f746(a0_s685 a0_v747);
static a0_s685 a0_f757(a0_s685 a0_v758,double a0_v759);
static a0_s685 a0_f772(a0_s685 a0_v773,a0_s685 a0_v774);
static double a0_f789(a0_s685 a0_v790);
static a0_s685 a0_f804(uint32_t a0_v806);
static a0_s685 a0_f849(a0_s685 a0_v850,a0_s685 a0_v851,a0_s685 a0_v852,a0_s685 a0_v853);
static bool a0_f866(a0_s685 a0_v867);
static a0_s907 a0_f898(uint32_t a0_v899,uint32_t* a0_v901,uint32_t a0_v902,double* a0_v904,uint64_t a0_v905);
static void a0_f1035(a0_s892* a0_v1037,uint64_t a0_v1038,double a0_v1039,double a0_v1040,double* a0_v1041);
extern void* malloc(uint64_t a0_v1088);
extern void free(void* a0_v1090);
extern void* calloc(uint64_t a0_v1092,uint64_t a0_v1093);
extern void* memcpy(void* a0_v1095,void* a0_v1096,uint64_t a0_v1097);
static uint64_t a0_f1106(void);
static bool a0_f1116(uint64_t a0_v1117);
static void* a0_f1136(uint64_t a0_v1137);
static void* a0_f1153(uint64_t a0_v1154,uint64_t a0_v1155);
static uint8_t* a0_f1189(uint64_t a0_v1190);
static void a0_f1212(uint8_t* a0_v1213);
static a0_s1223 a0_f1220(uint64_t a0_v1221,uint64_t a0_v1222);
static void a0_f1327(uint8_t* a0_v1328);
static a0_s1223 a0_f1346(uint8_t* a0_v1347,uint64_t a0_v1348,uint64_t a0_v1349,uint64_t a0_v1350);
static a0_s1409 a0_f1407(uint64_t a0_v1408);
static a0_s1409 a0_f1453(uint8_t* a0_v1454,uint64_t a0_v1455);
static void a0_f1501(a0_s1401* a0_v1503);
static void a0_f1532(a0_s1401* a0_v1533);
static uint64_t a0_f1539(a0_s1401* a0_v1540);
static uint64_t a0_f1545(a0_s1401* a0_v1546);
static a0_s1223 a0_f1554(a0_s1401* a0_v1555,uint64_t a0_v1556,uint64_t a0_v1557);
static a0_s1223 a0_f1698(a0_s1401* a0_v1699,uint8_t* a0_v1700,uint64_t a0_v1701,uint64_t a0_v1702,uint64_t a0_v1703);
static a0_s1801 a0_f1799(uint64_t a0_v1800);
static a0_s1801 a0_f1819(uint8_t* a0_v1820,uint64_t a0_v1821);
static void a0_f1840(a0_s1794* a0_v1842);
static void a0_f1859(a0_s1794* a0_v1860);
static uint64_t a0_f1874(a0_s1794* a0_v1875);
static a0_s1223 a0_f1881(a0_s1794* a0_v1882,uint64_t a0_v1883,uint64_t a0_v1884);
static a0_s1938 a0_f1933(a0_s1794* a0_v1934,uint8_t* a0_v1935,uint64_t a0_v1936,uint64_t a0_v1937);
static a0_s1223 a0_f1996(a0_s1794* a0_v1997,uint8_t* a0_v1998,uint64_t a0_v1999,uint64_t a0_v2000,uint64_t a0_v2001);
extern double sin(double a0_v5013);
extern double cos(double a0_v5015);
static void a0_f5028(float* a0_v5031,a0_s4539* a0_v5033,double a0_v5034);
extern double exp(double a0_v5203);
static double a0_f5210(double a0_v5211,double a0_v5212,bool a0_v5213);
static void a0_f5268(double* a0_v5269,double a0_v5270,double a0_v5271,double a0_v5272,double a0_v5273,bool a0_v5274);
extern void* memset(void* a0_v6020,int32_t a0_v6021,uint64_t a0_v6022);
extern double sqrt(double a0_v6024);
extern double floor(double a0_v6026);
static uint8_t a0_f6043(uint8_t a0_v6044,uint32_t a0_v6045);
static void a0_f6062(a0_s6027* a0_v6064,int32_t a0_v6065,int32_t a0_v6066,a0_s6033 a0_v6067,double a0_v6068);
static a0_s6033 a0_f6237(uint32_t a0_v6238);
static a0_s6038 a0_f6317(a0_s6027* a0_v6318,float* a0_v6319);
static a0_s6038 a0_f6356(a0_s6038 a0_v6357,a0_s6038 a0_v6358,double a0_v6359);
static void a0_f6396(a0_s6027* a0_v6397,a0_s6038 a0_v6398,a0_s6038 a0_v6399,a0_s6033 a0_v6400,double a0_v6401);
static void a0_f6624(a0_s6027* a0_v6625,a0_s6038 a0_v6626,double a0_v6627);
static void a0_f6761(a0_s6027* a0_v6762,float* a0_v6763,uint32_t a0_v6764,double a0_v6765,uint32_t a0_v6766);
static int32_t a0_f6937(uint8_t* a0_v6938,uint32_t a0_v6939,double a0_v6940,double a0_v6941,uint32_t a0_v6942);
extern double sin(double a0_v5389);
extern double cos(double a0_v5391);
static a0_s5400 a0_f5404(double a0_v5405);
static a0_s5392 a0_f5567(void);
static void a0_f5662(float* a0_v5663,a0_s4539* a0_v5664,double* a0_v5665,uint32_t a0_v5666,uint32_t a0_v5667);
static a0_s2149 a0_f7724(void);
static void a0_f7736(a0_s2149* a0_v7756);
static bool a0_f7757(a0_s2149* a0_v7843,a0_s2140 a0_v7844);
static a0_s1797 a0_f8022(void);
static void a0_f8050(a0_s1797* a0_v8070);
static bool a0_f8086(a0_s1797* a0_v8172,a0_s1788 a0_v8173);
static void a0_f8238(a0_s2140* a0_v8274);
static bool a0_f8275(a0_s2149* a0_v8442,uint64_t a0_v8443);
static void a0_f8444(a0_s1788* a0_v8480);
static bool a0_f8481(a0_s1797* a0_v8648,uint64_t a0_v8649);
int32_t cw_glass_frame(double a0_v7164,float* a0_v7165,uint32_t a0_v7166) {
uint32_t a0_t7168 = a0_v7166;
uint32_t a0_t7169 = a0_c5027;
bool a0_t7170 = a0_t7168<a0_t7169;
if (a0_t7170) {
int32_t a0_t7172 = (int32_t)(1ULL);
return a0_t7172;
}
a0_s4539 a0_t7175;
{
uint32_t a0_t7178 = (uint32_t)(6ULL);
double a0_t7179 = a0_v7164;
double a0_t7180 = (double)(0.0);
double a0_t7181 = (double)(0.0);
double a0_t7182 = (double)(0.0);
a0_s4634 a0_t7177 = a0_f4971(a0_t7178,a0_t7179,a0_t7180,a0_t7181,a0_t7182);
a0_s4634 a0_v7447 = a0_t7177;
a0_s4634 a0_t7462 = a0_v7447;
uint32_t a0_t7460 = a0_t7462.tag;
uint32_t a0_t7461 = (uint32_t)(0ULL);
bool a0_t7463 = a0_t7460==a0_t7461;
if (a0_t7463) {
a0_s4634 a0_t7450 = a0_v7447;
a0_s4539 a0_t7449 = a0_t7450.payload.v0.a0_m7333;
a0_s4539 a0_v7451 = a0_t7449;
a0_s4539 a0_t7189 = a0_v7451;
a0_t7175 = a0_t7189;goto a0_yield7175;
}
{
a0_s4634 a0_t7454 = a0_v7447;
int32_t a0_t7453 = a0_t7454.payload.v1.a0_m7335;
int32_t a0_v7455 = a0_t7453;
{
int32_t a0_t7196 = a0_v7455;
return a0_t7196;
}
}
}
a0_yield7175:;
a0_s4539 a0_v7198 = a0_t7175;
float* a0_t7201 = a0_v7165;
void *a0_p7202 = (void*)&a0_v7198;
a0_s4539* a0_t7203 = a0_p7202;
a0_s4539* a0_t7204 = (a0_s4539*)a0_t7203;
double a0_t7205 = a0_v7164;
a0_f5028(a0_t7201,a0_t7204,a0_t7205);
a0_unit a0_t7200 = {};
int32_t a0_t7207 = (int32_t)(0ULL);
return a0_t7207;
}
int32_t cw_opening_frame(double a0_v7210,uint8_t* a0_v7211,uint32_t a0_v7212,uint32_t a0_v7213,double* a0_v7214) {
uint32_t a0_t7216 = a0_v7212;
uint32_t a0_t7217 = (uint32_t)(128ULL);
bool a0_t7218 = a0_t7216<a0_t7217;
bool a0_t7222 = a0_t7218;
if (!a0_t7222) {
uint32_t a0_t7219 = a0_v7212;
uint32_t a0_t7220 = (uint32_t)(1536ULL);
bool a0_t7221 = a0_t7219>a0_t7220;
a0_t7222 = a0_t7221;
}
bool a0_t7230 = a0_t7222;
if (!a0_t7230) {
uint32_t a0_t7223 = a0_v7213;
uint32_t a0_t7224 = a0_v7212;
uint32_t a0_t7225 = a0_v7212;
uint32_t a0_t7226 = (uint32_t)((uint64_t)a0_t7224*(uint64_t)a0_t7225);
uint32_t a0_t7227 = (uint32_t)(4ULL);
uint32_t a0_t7228 = (uint32_t)((uint64_t)a0_t7226*(uint64_t)a0_t7227);
bool a0_t7229 = a0_t7223<a0_t7228;
a0_t7230 = a0_t7229;
}
if (a0_t7230) {
int32_t a0_t7232 = (int32_t)(1ULL);
int32_t a0_t7233 = (int32_t)(0ULL-(uint64_t)a0_t7232);
return a0_t7233;
}
double a0_t7238 = a0_v7210;
double a0_t7239 = (double)(0.0);
bool a0_t7240 = true;
double a0_t7237 = a0_f5210(a0_t7238,a0_t7239,a0_t7240);
double a0_v7241 = a0_t7237;
double a0_t7242 = a0_v7241;
double a0_t7243 = (double)(1.0);
bool a0_t7244 = a0_t7242>=a0_t7243;
if (a0_t7244) {
int32_t a0_t7246 = (int32_t)(0ULL);
return a0_t7246;
}
double* a0_t7249 = a0_v7214;
int64_t a0_t7250 = (int64_t)(0ULL);
void *a0_p7251 = (uint8_t*)a0_t7249 + (intptr_t)a0_t7250 * (intptr_t)sizeof(double);
double a0_t7254 = a0_v7210;
double a0_t7255 = (double)(0.16);
double a0_t7256 = a0_t7254/a0_t7255;
double a0_t7253 = a0_f4576(a0_t7256);
double a0_t7257 = (double)(1.0);
double a0_t7260 = a0_v7241;
double a0_t7261 = (double)(0.31);
double a0_t7262 = a0_t7260-a0_t7261;
double a0_t7263 = (double)(0.69);
double a0_t7264 = a0_t7262/a0_t7263;
double a0_t7259 = a0_f4576(a0_t7264);
double a0_t7265 = a0_t7257-a0_t7259;
double a0_t7266 = a0_t7253*a0_t7265;
__builtin_memcpy(a0_p7251,&a0_t7266,sizeof(a0_t7266));
double* a0_t7268 = a0_v7214;
int64_t a0_t7269 = (int64_t)(1ULL);
void *a0_p7270 = (uint8_t*)a0_t7268 + (intptr_t)a0_t7269 * (intptr_t)sizeof(double);
double a0_t7273 = a0_v7210;
double a0_t7274 = (double)(0.36);
double a0_t7275 = a0_t7273/a0_t7274;
double a0_t7272 = a0_f4576(a0_t7275);
double a0_t7276 = (double)(1.0);
double a0_t7279 = a0_v7241;
double a0_t7280 = (double)(0.55);
double a0_t7281 = a0_t7279/a0_t7280;
double a0_t7278 = a0_f4576(a0_t7281);
double a0_t7282 = a0_t7276-a0_t7278;
double a0_t7283 = a0_t7272*a0_t7282;
__builtin_memcpy(a0_p7270,&a0_t7283,sizeof(a0_t7283));
double* a0_t7285 = a0_v7214;
int64_t a0_t7286 = (int64_t)(2ULL);
void *a0_p7287 = (uint8_t*)a0_t7285 + (intptr_t)a0_t7286 * (intptr_t)sizeof(double);
double a0_t7290 = a0_v7241;
double a0_t7291 = (double)(0.22);
double a0_t7292 = a0_t7290-a0_t7291;
double a0_t7293 = (double)(0.78);
double a0_t7294 = a0_t7292/a0_t7293;
double a0_t7289 = a0_f4576(a0_t7294);
__builtin_memcpy(a0_p7287,&a0_t7289,sizeof(a0_t7289));
uint8_t* a0_t7298 = a0_v7211;
uint32_t a0_t7299 = a0_v7212;
double a0_t7300 = a0_v7210;
double a0_t7301 = a0_v7241;
uint32_t a0_t7302 = (uint32_t)(6ULL);
int32_t a0_t7297 = a0_f6937(a0_t7298,a0_t7299,a0_t7300,a0_t7301,a0_t7302);
int32_t a0_t7303 = (int32_t)(0ULL);
bool a0_t7304 = a0_t7297!=a0_t7303;
if (a0_t7304) {
int32_t a0_t7306 = (int32_t)(1ULL);
int32_t a0_t7307 = (int32_t)(0ULL-(uint64_t)a0_t7306);
return a0_t7307;
}
int32_t a0_t7310 = (int32_t)(1ULL);
return a0_t7310;
}
static double a0_f4555(double a0_v4556,double a0_v4557,double a0_v4558) {
double a0_t4560 = a0_v4556;
double a0_t4561 = a0_v4557;
bool a0_t4562 = a0_t4560<a0_t4561;
if (a0_t4562) {
double a0_t4564 = a0_v4557;
return a0_t4564;
}
double a0_t4567 = a0_v4556;
double a0_t4568 = a0_v4558;
bool a0_t4569 = a0_t4567>a0_t4568;
if (a0_t4569) {
double a0_t4571 = a0_v4558;
return a0_t4571;
}
double a0_t4574 = a0_v4556;
return a0_t4574;
}
static double a0_f4576(double a0_v4577) {
double a0_t4581 = a0_v4577;
double a0_t4582 = (double)(0.0);
double a0_t4583 = (double)(1.0);
double a0_t4580 = a0_f4555(a0_t4581,a0_t4582,a0_t4583);
double a0_v4584 = a0_t4580;
double a0_t4585 = a0_v4584;
double a0_t4586 = a0_v4584;
double a0_t4587 = a0_t4585*a0_t4586;
double a0_t4588 = (double)(3.0);
double a0_t4589 = (double)(2.0);
double a0_t4590 = a0_v4584;
double a0_t4591 = a0_t4589*a0_t4590;
double a0_t4592 = a0_t4588-a0_t4591;
double a0_t4593 = a0_t4587*a0_t4592;
return a0_t4593;
}
static a0_s1938 a0_f4595(a0_s2151* a0_v4596,int32_t a0_v4597,uint32_t a0_v4598,uint32_t a0_v4599,double a0_v4600) {
a0_s2151* a0_t4604 = a0_v4596;
int32_t a0_t4607 = a0_v4597;
uint32_t a0_t4609 = a0_v4598;
uint32_t a0_t4611 = a0_v4599;
double a0_t4613 = a0_v4600;
a0_s2140 a0_t4605;
a0_t4605.a0_m2142 = a0_t4607;
a0_t4605.a0_m2143 = a0_t4609;
a0_t4605.a0_m2144 = a0_t4611;
a0_t4605.a0_m2145 = a0_t4613;
int32_t a0_t4603 = a0_f3923(a0_t4604,a0_t4605);
int32_t a0_v4614 = a0_t4603;
int32_t a0_t4615 = a0_v4614;
int32_t a0_t4616 = (int32_t)(0ULL);
bool a0_t4617 = a0_t4615!=a0_t4616;
if (a0_t4617) {
int32_t a0_t4621 = a0_v4614;
a0_s1938 a0_t4620;__builtin_memset(&a0_t4620,0,sizeof(a0_t4620));
a0_t4620.tag=1U;
a0_t4620.payload.v1.a0_m7331=a0_t4621;
return a0_t4620;
}
a0_unit a0_t4626 = {};
a0_s1938 a0_t4625;__builtin_memset(&a0_t4625,0,sizeof(a0_t4625));
a0_t4625.tag=0U;
a0_t4625.payload.v0.a0_m7329=a0_t4626;
return a0_t4625;
}
static a0_s4634 a0_f4628(a0_s2151* a0_v4629,double a0_v4630,double a0_v4631,double a0_v4632,double a0_v4633) {
a0_s2151* a0_t4636 = a0_v4629;
void *a0_p4637 = (uint8_t*)a0_t4636 + 0ULL;
uint32_t a0_t4637;
__builtin_memcpy(&a0_t4637,a0_p4637,sizeof(a0_t4637));
uint32_t a0_v4638 = a0_t4637;
uint32_t a0_t4639 = (uint32_t)(0ULL);
uint32_t a0_v4640 = a0_t4639;
while (true) {
uint32_t a0_t4641 = a0_v4640;
uint32_t a0_t4642 = a0_v4638;
bool a0_t4643 = a0_t4641<a0_t4642;
if (!a0_t4643) break;
{
uint32_t a0_t4645 = a0_v4640;
double a0_t4646 = (double)a0_t4645;
double a0_v4647 = a0_t4646;
double a0_t4648 = a0_v4630;
double a0_t4649 = (double)(0.41);
double a0_t4650 = (double)(0.067);
double a0_t4651 = a0_v4647;
double a0_t4652 = a0_t4650*a0_t4651;
double a0_t4653 = a0_t4649+a0_t4652;
double a0_t4654 = a0_t4648*a0_t4653;
double a0_t4655 = (double)(1.79);
double a0_t4656 = a0_v4647;
double a0_t4657 = a0_t4655*a0_t4656;
double a0_t4658 = a0_t4654+a0_t4657;
double a0_t4659 = a0_v4631;
double a0_t4660 = (double)(0.41);
double a0_t4661 = a0_t4659*a0_t4660;
double a0_t4662 = a0_t4658+a0_t4661;
double a0_v4663 = a0_t4662;
a0_unit a0_t4681 = {};
{
a0_s2151* a0_t4666 = a0_v4629;
int32_t a0_t4667 = a0_c2113;
uint32_t a0_t4668 = a0_v4640;
uint32_t a0_t4669 = (uint32_t)(0ULL);
double a0_t4670 = (double)(1.26);
double a0_t4671 = (double)(0.92);
double a0_t4674 = a0_v4663;
double a0_t4673 = sin(a0_t4674);
double a0_t4675 = a0_t4671*a0_t4673;
double a0_t4676 = a0_t4670+a0_t4675;
double a0_t4677 = a0_v4633;
double a0_t4678 = (double)(0.34);
double a0_t4679 = a0_t4677*a0_t4678;
double a0_t4680 = a0_t4676+a0_t4679;
a0_s1938 a0_t4665 = a0_f4595(a0_t4666,a0_t4667,a0_t4668,a0_t4669,a0_t4680);
a0_s1938 a0_v7468 = a0_t4665;
a0_s1938 a0_t7477 = a0_v7468;
uint32_t a0_t7474 = a0_t7477.tag;
uint32_t a0_t7475 = (uint32_t)(1ULL);
bool a0_t7476 = a0_t7474==a0_t7475;
if (a0_t7476) {
a0_s1938 a0_t7480 = a0_v7468;
int32_t a0_t7479 = a0_t7480.payload.v1.a0_m7331;
a0_s4634 a0_t7471;__builtin_memset(&a0_t7471,0,sizeof(a0_t7471));
a0_t7471.tag=1U;
a0_t7471.payload.v1.a0_m7335=a0_t7479;
return a0_t7471;
}
a0_s1938 a0_t7482 = a0_v7468;
a0_unit a0_t7481 = a0_t7482.payload.v0.a0_m7329;
goto a0_yield4681;
}
a0_yield4681:;
a0_unit a0_t4704 = {};
{
a0_s2151* a0_t4685 = a0_v4629;
int32_t a0_t4686 = a0_c2115;
uint32_t a0_t4687 = a0_v4640;
uint32_t a0_t4688 = (uint32_t)(0ULL);
double a0_t4689 = (double)(0.69);
double a0_t4690 = a0_v4647;
double a0_t4691 = a0_t4689*a0_t4690;
double a0_t4692 = (double)(0.85);
double a0_t4695 = (double)(1.13);
double a0_t4696 = a0_v4663;
double a0_t4697 = a0_t4695*a0_t4696;
double a0_t4694 = cos(a0_t4697);
double a0_t4698 = a0_t4692*a0_t4694;
double a0_t4699 = a0_t4691+a0_t4698;
double a0_t4700 = a0_v4632;
double a0_t4701 = (double)(0.52);
double a0_t4702 = a0_t4700*a0_t4701;
double a0_t4703 = a0_t4699+a0_t4702;
a0_s1938 a0_t4684 = a0_f4595(a0_t4685,a0_t4686,a0_t4687,a0_t4688,a0_t4703);
a0_s1938 a0_v7483 = a0_t4684;
a0_s1938 a0_t7492 = a0_v7483;
uint32_t a0_t7489 = a0_t7492.tag;
uint32_t a0_t7490 = (uint32_t)(1ULL);
bool a0_t7491 = a0_t7489==a0_t7490;
if (a0_t7491) {
a0_s1938 a0_t7495 = a0_v7483;
int32_t a0_t7494 = a0_t7495.payload.v1.a0_m7331;
a0_s4634 a0_t7486;__builtin_memset(&a0_t7486,0,sizeof(a0_t7486));
a0_t7486.tag=1U;
a0_t7486.payload.v1.a0_m7335=a0_t7494;
return a0_t7486;
}
a0_s1938 a0_t7497 = a0_v7483;
a0_unit a0_t7496 = a0_t7497.payload.v0.a0_m7329;
goto a0_yield4704;
}
a0_yield4704:;
void *a0_p4706 = (void*)&a0_v4640;
uint32_t a0_t4706;
__builtin_memcpy(&a0_t4706,a0_p4706,sizeof(a0_t4706));
uint32_t a0_t4707 = (uint32_t)(1ULL);
uint32_t a0_t4708 = (uint32_t)((uint64_t)a0_t4706+(uint64_t)a0_t4707);
__builtin_memcpy(a0_p4706,&a0_t4708,sizeof(a0_t4708));
}
}
void *a0_p4710 = (void*)&a0_v4640;
uint32_t a0_t4711 = (uint32_t)(1ULL);
__builtin_memcpy(a0_p4710,&a0_t4711,sizeof(a0_t4711));
while (true) {
uint32_t a0_t4713 = a0_v4640;
uint32_t a0_t4714 = a0_v4638;
bool a0_t4715 = a0_t4713<a0_t4714;
if (!a0_t4715) break;
{
int32_t a0_t4717;
uint32_t a0_t4718 = a0_v4640;
uint32_t a0_t4719 = (uint32_t)(1ULL);
uint32_t a0_t4720 = a0_t4718&a0_t4719;
uint32_t a0_t4721 = (uint32_t)(1ULL);
bool a0_t4722 = a0_t4720==a0_t4721;
if (a0_t4722) {
int32_t a0_t4724 = a0_c2117;
a0_t4717 = a0_t4724;goto a0_yield4717;
}
else {
{
int32_t a0_t4728 = a0_c2119;
a0_t4717 = a0_t4728;goto a0_yield4717;
}
}
a0_yield4717:;
int32_t a0_v4730 = a0_t4717;
a0_unit a0_t4740 = {};
{
a0_s2151* a0_t4733 = a0_v4629;
int32_t a0_t4734 = a0_v4730;
uint32_t a0_t4735 = a0_v4640;
uint32_t a0_t4736 = a0_v4640;
uint32_t a0_t4737 = (uint32_t)(1ULL);
uint32_t a0_t4738 = (uint32_t)((uint64_t)a0_t4736-(uint64_t)a0_t4737);
double a0_t4739 = (double)(0.0);
a0_s1938 a0_t4732 = a0_f4595(a0_t4733,a0_t4734,a0_t4735,a0_t4738,a0_t4739);
a0_s1938 a0_v7499 = a0_t4732;
a0_s1938 a0_t7508 = a0_v7499;
uint32_t a0_t7505 = a0_t7508.tag;
uint32_t a0_t7506 = (uint32_t)(1ULL);
bool a0_t7507 = a0_t7505==a0_t7506;
if (a0_t7507) {
a0_s1938 a0_t7511 = a0_v7499;
int32_t a0_t7510 = a0_t7511.payload.v1.a0_m7331;
a0_s4634 a0_t7502;__builtin_memset(&a0_t7502,0,sizeof(a0_t7502));
a0_t7502.tag=1U;
a0_t7502.payload.v1.a0_m7335=a0_t7510;
return a0_t7502;
}
a0_s1938 a0_t7513 = a0_v7499;
a0_unit a0_t7512 = a0_t7513.payload.v0.a0_m7329;
goto a0_yield4740;
}
a0_yield4740:;
void *a0_p4742 = (void*)&a0_v4640;
uint32_t a0_t4742;
__builtin_memcpy(&a0_t4742,a0_p4742,sizeof(a0_t4742));
uint32_t a0_t4743 = (uint32_t)(1ULL);
uint32_t a0_t4744 = (uint32_t)((uint64_t)a0_t4742+(uint64_t)a0_t4743);
__builtin_memcpy(a0_p4742,&a0_t4744,sizeof(a0_t4744));
}
}
uint32_t a0_t4746 = a0_v4638;
uint32_t a0_t4747 = (uint32_t)(2ULL);
bool a0_t4748 = a0_t4746>a0_t4747;
if (a0_t4748) {
a0_unit a0_t4759 = {};
{
a0_s2151* a0_t4752 = a0_v4629;
int32_t a0_t4753 = a0_c2119;
uint32_t a0_t4754 = (uint32_t)(0ULL);
uint32_t a0_t4755 = a0_v4638;
uint32_t a0_t4756 = (uint32_t)(1ULL);
uint32_t a0_t4757 = (uint32_t)((uint64_t)a0_t4755-(uint64_t)a0_t4756);
double a0_t4758 = (double)(0.0);
a0_s1938 a0_t4751 = a0_f4595(a0_t4752,a0_t4753,a0_t4754,a0_t4757,a0_t4758);
a0_s1938 a0_v7515 = a0_t4751;
a0_s1938 a0_t7524 = a0_v7515;
uint32_t a0_t7521 = a0_t7524.tag;
uint32_t a0_t7522 = (uint32_t)(1ULL);
bool a0_t7523 = a0_t7521==a0_t7522;
if (a0_t7523) {
a0_s1938 a0_t7527 = a0_v7515;
int32_t a0_t7526 = a0_t7527.payload.v1.a0_m7331;
a0_s4634 a0_t7518;__builtin_memset(&a0_t7518,0,sizeof(a0_t7518));
a0_t7518.tag=1U;
a0_t7518.payload.v1.a0_m7335=a0_t7526;
return a0_t7518;
}
a0_s1938 a0_t7529 = a0_v7515;
a0_unit a0_t7528 = a0_t7529.payload.v0.a0_m7329;
goto a0_yield4759;
}
a0_yield4759:;
}
uint32_t a0_t4764 = a0_v4638;
double a0_t4766 = (double)(0.0);
double a0_t4769 = (double)(0.0);
a0_a7316 a0_t4768;
for(uint64_t a0_i4768=0;a0_i4768<6ULL;a0_i4768++){a0_t4768.data[a0_i4768]=a0_t4769;}
double a0_t4773 = (double)(0.0);
a0_a7316 a0_t4772;
for(uint64_t a0_i4772=0;a0_i4772<6ULL;a0_i4772++){a0_t4772.data[a0_i4772]=a0_t4773;}
double a0_t4777 = (double)(0.0);
a0_a7316 a0_t4776;
for(uint64_t a0_i4776=0;a0_i4776<6ULL;a0_i4776++){a0_t4776.data[a0_i4776]=a0_t4777;}
double a0_t4781 = (double)(0.0);
a0_a7318 a0_t4780;
for(uint64_t a0_i4780=0;a0_i4780<12ULL;a0_i4780++){a0_t4780.data[a0_i4780]=a0_t4781;}
a0_s4539 a0_t4762;
a0_t4762.a0_m4541 = a0_t4764;
a0_t4762.a0_m4542 = a0_t4766;
a0_t4762.a0_m4545 = a0_t4768;
a0_t4762.a0_m4548 = a0_t4772;
a0_t4762.a0_m4551 = a0_t4776;
a0_t4762.a0_m4554 = a0_t4780;
a0_s4539 a0_v4783 = a0_t4762;
void *a0_p4784 = (void*)&a0_v4640;
uint32_t a0_t4785 = (uint32_t)(0ULL);
__builtin_memcpy(a0_p4784,&a0_t4785,sizeof(a0_t4785));
while (true) {
uint32_t a0_t4787 = a0_v4640;
uint32_t a0_t4788 = a0_v4638;
bool a0_t4789 = a0_t4787<a0_t4788;
if (!a0_t4789) break;
{
a0_unit a0_t4813 = {};
{
a0_s2151* a0_t4793 = a0_v4629;
int32_t a0_t4794 = a0_c2111;
uint32_t a0_t4795 = a0_v4640;
uint32_t a0_t4796 = (uint32_t)(0ULL);
double a0_t4797 = (double)(0.56);
double a0_t4800 = (double)(0.53);
double a0_t4801 = a0_v4630;
double a0_t4802 = a0_t4800*a0_t4801;
uint32_t a0_t4803 = a0_v4640;
double a0_t4804 = (double)a0_t4803;
double a0_t4805 = a0_t4802+a0_t4804;
double a0_t4806 = a0_v4632;
double a0_t4807 = a0_t4805+a0_t4806;
double a0_t4799 = sin(a0_t4807);
double a0_t4808 = a0_t4797*a0_t4799;
double a0_t4809 = (double)(0.31);
double a0_t4810 = a0_v4633;
double a0_t4811 = a0_t4809*a0_t4810;
double a0_t4812 = a0_t4808+a0_t4811;
a0_s1938 a0_t4792 = a0_f4595(a0_t4793,a0_t4794,a0_t4795,a0_t4796,a0_t4812);
a0_s1938 a0_v7530 = a0_t4792;
a0_s1938 a0_t7539 = a0_v7530;
uint32_t a0_t7536 = a0_t7539.tag;
uint32_t a0_t7537 = (uint32_t)(1ULL);
bool a0_t7538 = a0_t7536==a0_t7537;
if (a0_t7538) {
a0_s1938 a0_t7542 = a0_v7530;
int32_t a0_t7541 = a0_t7542.payload.v1.a0_m7331;
a0_s4634 a0_t7533;__builtin_memset(&a0_t7533,0,sizeof(a0_t7533));
a0_t7533.tag=1U;
a0_t7533.payload.v1.a0_m7335=a0_t7541;
return a0_t7533;
}
a0_s1938 a0_t7544 = a0_v7530;
a0_unit a0_t7543 = a0_t7544.payload.v0.a0_m7329;
goto a0_yield4813;
}
a0_yield4813:;
a0_unit a0_t4835 = {};
{
a0_s2151* a0_t4817 = a0_v4629;
int32_t a0_t4818 = a0_c2113;
uint32_t a0_t4819 = a0_v4640;
uint32_t a0_t4820 = (uint32_t)(0ULL);
double a0_t4821 = (double)(0.47);
double a0_t4824 = (double)(0.36);
double a0_t4825 = a0_v4630;
double a0_t4826 = a0_t4824*a0_t4825;
double a0_t4827 = (double)(1.3);
uint32_t a0_t4828 = a0_v4640;
double a0_t4829 = (double)a0_t4828;
double a0_t4830 = a0_t4827*a0_t4829;
double a0_t4831 = a0_t4826+a0_t4830;
double a0_t4832 = a0_v4631;
double a0_t4833 = a0_t4831-a0_t4832;
double a0_t4823 = cos(a0_t4833);
double a0_t4834 = a0_t4821*a0_t4823;
a0_s1938 a0_t4816 = a0_f4595(a0_t4817,a0_t4818,a0_t4819,a0_t4820,a0_t4834);
a0_s1938 a0_v7545 = a0_t4816;
a0_s1938 a0_t7554 = a0_v7545;
uint32_t a0_t7551 = a0_t7554.tag;
uint32_t a0_t7552 = (uint32_t)(1ULL);
bool a0_t7553 = a0_t7551==a0_t7552;
if (a0_t7553) {
a0_s1938 a0_t7557 = a0_v7545;
int32_t a0_t7556 = a0_t7557.payload.v1.a0_m7331;
a0_s4634 a0_t7548;__builtin_memset(&a0_t7548,0,sizeof(a0_t7548));
a0_t7548.tag=1U;
a0_t7548.payload.v1.a0_m7335=a0_t7556;
return a0_t7548;
}
a0_s1938 a0_t7559 = a0_v7545;
a0_unit a0_t7558 = a0_t7559.payload.v0.a0_m7329;
goto a0_yield4835;
}
a0_yield4835:;
void *a0_p4837 = (void*)&a0_v4783;
void *a0_p4838 = (uint8_t*)a0_p4837 + 16ULL;
uint32_t a0_t4839 = a0_v4640;
if((uint64_t)a0_t4839>=6ULL)__builtin_trap();
void *a0_p4840 = (uint8_t*)a0_p4838 + (intptr_t)a0_t4839 * (intptr_t)sizeof(double);
double a0_t4846;
{
a0_s2151* a0_t4843 = a0_v4629;
uint32_t a0_t4844 = a0_v4640;
int32_t a0_t4845 = (int32_t)(0ULL);
a0_s4079 a0_t4842 = a0_f4174(a0_t4843,a0_t4844,a0_t4845);
a0_s4079 a0_v7560 = a0_t4842;
a0_s4079 a0_t7569 = a0_v7560;
uint32_t a0_t7566 = a0_t7569.tag;
uint32_t a0_t7567 = (uint32_t)(1ULL);
bool a0_t7568 = a0_t7566==a0_t7567;
if (a0_t7568) {
a0_s4079 a0_t7572 = a0_v7560;
int32_t a0_t7571 = a0_t7572.payload.v1.a0_m7365;
a0_s4634 a0_t7563;__builtin_memset(&a0_t7563,0,sizeof(a0_t7563));
a0_t7563.tag=1U;
a0_t7563.payload.v1.a0_m7335=a0_t7571;
return a0_t7563;
}
a0_s4079 a0_t7574 = a0_v7560;
double a0_t7573 = a0_t7574.payload.v0.a0_m7363;
a0_t4846 = a0_t7573;goto a0_yield4846;
}
a0_yield4846:;
__builtin_memcpy(a0_p4840,&a0_t4846,sizeof(a0_t4846));
void *a0_p4848 = (void*)&a0_v4783;
void *a0_p4849 = (uint8_t*)a0_p4848 + 64ULL;
uint32_t a0_t4850 = a0_v4640;
if((uint64_t)a0_t4850>=6ULL)__builtin_trap();
void *a0_p4851 = (uint8_t*)a0_p4849 + (intptr_t)a0_t4850 * (intptr_t)sizeof(double);
double a0_t4857;
{
a0_s2151* a0_t4854 = a0_v4629;
uint32_t a0_t4855 = a0_v4640;
int32_t a0_t4856 = (int32_t)(1ULL);
a0_s4079 a0_t4853 = a0_f4174(a0_t4854,a0_t4855,a0_t4856);
a0_s4079 a0_v7575 = a0_t4853;
a0_s4079 a0_t7584 = a0_v7575;
uint32_t a0_t7581 = a0_t7584.tag;
uint32_t a0_t7582 = (uint32_t)(1ULL);
bool a0_t7583 = a0_t7581==a0_t7582;
if (a0_t7583) {
a0_s4079 a0_t7587 = a0_v7575;
int32_t a0_t7586 = a0_t7587.payload.v1.a0_m7365;
a0_s4634 a0_t7578;__builtin_memset(&a0_t7578,0,sizeof(a0_t7578));
a0_t7578.tag=1U;
a0_t7578.payload.v1.a0_m7335=a0_t7586;
return a0_t7578;
}
a0_s4079 a0_t7589 = a0_v7575;
double a0_t7588 = a0_t7589.payload.v0.a0_m7363;
a0_t4857 = a0_t7588;goto a0_yield4857;
}
a0_yield4857:;
__builtin_memcpy(a0_p4851,&a0_t4857,sizeof(a0_t4857));
void *a0_p4859 = (void*)&a0_v4783;
void *a0_p4860 = (uint8_t*)a0_p4859 + 112ULL;
uint32_t a0_t4861 = a0_v4640;
if((uint64_t)a0_t4861>=6ULL)__builtin_trap();
void *a0_p4862 = (uint8_t*)a0_p4860 + (intptr_t)a0_t4861 * (intptr_t)sizeof(double);
double a0_t4868;
{
a0_s2151* a0_t4865 = a0_v4629;
uint32_t a0_t4866 = a0_v4640;
int32_t a0_t4867 = (int32_t)(2ULL);
a0_s4079 a0_t4864 = a0_f4174(a0_t4865,a0_t4866,a0_t4867);
a0_s4079 a0_v7590 = a0_t4864;
a0_s4079 a0_t7599 = a0_v7590;
uint32_t a0_t7596 = a0_t7599.tag;
uint32_t a0_t7597 = (uint32_t)(1ULL);
bool a0_t7598 = a0_t7596==a0_t7597;
if (a0_t7598) {
a0_s4079 a0_t7602 = a0_v7590;
int32_t a0_t7601 = a0_t7602.payload.v1.a0_m7365;
a0_s4634 a0_t7593;__builtin_memset(&a0_t7593,0,sizeof(a0_t7593));
a0_t7593.tag=1U;
a0_t7593.payload.v1.a0_m7335=a0_t7601;
return a0_t7593;
}
a0_s4079 a0_t7604 = a0_v7590;
double a0_t7603 = a0_t7604.payload.v0.a0_m7363;
a0_t4868 = a0_t7603;goto a0_yield4868;
}
a0_yield4868:;
__builtin_memcpy(a0_p4862,&a0_t4868,sizeof(a0_t4868));
void *a0_p4870 = (void*)&a0_v4640;
uint32_t a0_t4870;
__builtin_memcpy(&a0_t4870,a0_p4870,sizeof(a0_t4870));
uint32_t a0_t4871 = (uint32_t)(1ULL);
uint32_t a0_t4872 = (uint32_t)((uint64_t)a0_t4870+(uint64_t)a0_t4871);
__builtin_memcpy(a0_p4870,&a0_t4872,sizeof(a0_t4872));
}
}
uint64_t a0_t4874 = (uint64_t)(0ULL);
uint64_t a0_v4875 = a0_t4874;
while (true) {
uint64_t a0_t4876 = a0_v4875;
a0_s2151* a0_t4877 = a0_v4629;
void *a0_p4878 = (uint8_t*)a0_t4877 + 8ULL;
uint64_t a0_t4878;
__builtin_memcpy(&a0_t4878,a0_p4878,sizeof(a0_t4878));
bool a0_t4879 = a0_t4876<a0_t4878;
if (!a0_t4879) break;
{
void *a0_p4881 = (void*)&a0_v4783;
void *a0_p4882 = (uint8_t*)a0_p4881 + 8ULL;
double a0_t4882;
__builtin_memcpy(&a0_t4882,a0_p4882,sizeof(a0_t4882));
a0_s2151* a0_t4885 = a0_v4629;
void *a0_p4886 = (uint8_t*)a0_t4885 + 16ULL;
a0_s685* a0_t4886;
__builtin_memcpy(&a0_t4886,a0_p4886,sizeof(a0_t4886));
uint64_t a0_t4887 = a0_v4875;
void *a0_p4888 = (uint8_t*)a0_t4886 + (intptr_t)a0_t4887 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4888;
__builtin_memcpy(&a0_t4888,a0_p4888,sizeof(a0_t4888));
double a0_t4884 = a0_f789(a0_t4888);
double a0_t4889 = a0_t4882+a0_t4884;
__builtin_memcpy(a0_p4882,&a0_t4889,sizeof(a0_t4889));
void *a0_p4890 = (void*)&a0_v4875;
uint64_t a0_t4890;
__builtin_memcpy(&a0_t4890,a0_p4890,sizeof(a0_t4890));
uint64_t a0_t4891 = (uint64_t)(1ULL);
uint64_t a0_t4892 = (uint64_t)((uint64_t)a0_t4890+(uint64_t)a0_t4891);
__builtin_memcpy(a0_p4890,&a0_t4892,sizeof(a0_t4892));
}
}
a0_s4539 a0_t4894 = a0_v4783;
double a0_t4895 = a0_t4894.a0_m4542;
double a0_t4896 = (double)(0.99999999);
bool a0_t4897 = a0_t4895>=a0_t4896;
bool a0_t4902 = a0_t4897;
if (a0_t4902) {
a0_s4539 a0_t4898 = a0_v4783;
double a0_t4899 = a0_t4898.a0_m4542;
double a0_t4900 = (double)(1.00000001);
bool a0_t4901 = a0_t4899<=a0_t4900;
a0_t4902 = a0_t4901;
}
bool a0_t4903 = !a0_t4902;
if (a0_t4903) {
int32_t a0_t4907 = (int32_t)(406ULL);
a0_s4634 a0_t4906;__builtin_memset(&a0_t4906,0,sizeof(a0_t4906));
a0_t4906.tag=1U;
a0_t4906.payload.v1.a0_m7335=a0_t4907;
return a0_t4906;
}
void *a0_p4910 = (void*)&a0_v4640;
uint32_t a0_t4911 = (uint32_t)(0ULL);
__builtin_memcpy(a0_p4910,&a0_t4911,sizeof(a0_t4911));
while (true) {
uint32_t a0_t4913 = a0_v4640;
uint32_t a0_t4914 = (uint32_t)(12ULL);
bool a0_t4915 = a0_t4913<a0_t4914;
if (!a0_t4915) break;
{
uint32_t a0_t4917 = a0_v4640;
uint32_t a0_t4918 = a0_v4638;
uint32_t a0_t4919 = (uint32_t)a0_udiv(a0_t4917,a0_t4918,32,1);
uint32_t a0_v4920 = a0_t4919;
uint32_t a0_t4921 = a0_v4640;
uint32_t a0_t4922 = (uint32_t)(1ULL);
uint32_t a0_t4923 = (uint32_t)((uint64_t)a0_t4921+(uint64_t)a0_t4922);
uint32_t a0_t4924 = a0_v4638;
uint32_t a0_t4925 = (uint32_t)a0_udiv(a0_t4923,a0_t4924,32,1);
uint32_t a0_v4926 = a0_t4925;
double a0_t4927 = (double)(0.91);
uint32_t a0_t4928 = a0_v4640;
double a0_t4929 = (double)a0_t4928;
double a0_t4930 = a0_t4927*a0_t4929;
double a0_v4931 = a0_t4930;
void *a0_p4932 = (void*)&a0_v4783;
void *a0_p4933 = (uint8_t*)a0_p4932 + 160ULL;
uint32_t a0_t4934 = a0_v4640;
if((uint64_t)a0_t4934>=12ULL)__builtin_trap();
void *a0_p4935 = (uint8_t*)a0_p4933 + (intptr_t)a0_t4934 * (intptr_t)sizeof(double);
double a0_t4936 = (double)(0.72);
void *a0_p4937 = (void*)&a0_v4783;
void *a0_p4938 = (uint8_t*)a0_p4937 + 16ULL;
uint32_t a0_t4939 = a0_v4920;
if((uint64_t)a0_t4939>=6ULL)__builtin_trap();
void *a0_p4940 = (uint8_t*)a0_p4938 + (intptr_t)a0_t4939 * (intptr_t)sizeof(double);
double a0_t4940;
__builtin_memcpy(&a0_t4940,a0_p4940,sizeof(a0_t4940));
double a0_t4941 = a0_t4936*a0_t4940;
double a0_t4942 = (double)(0.50);
void *a0_p4943 = (void*)&a0_v4783;
void *a0_p4944 = (uint8_t*)a0_p4943 + 64ULL;
uint32_t a0_t4945 = a0_v4926;
if((uint64_t)a0_t4945>=6ULL)__builtin_trap();
void *a0_p4946 = (uint8_t*)a0_p4944 + (intptr_t)a0_t4945 * (intptr_t)sizeof(double);
double a0_t4946;
__builtin_memcpy(&a0_t4946,a0_p4946,sizeof(a0_t4946));
double a0_t4949 = a0_v4931;
double a0_t4948 = cos(a0_t4949);
double a0_t4950 = a0_t4946*a0_t4948;
void *a0_p4951 = (void*)&a0_v4783;
void *a0_p4952 = (uint8_t*)a0_p4951 + 112ULL;
uint32_t a0_t4953 = a0_v4926;
if((uint64_t)a0_t4953>=6ULL)__builtin_trap();
void *a0_p4954 = (uint8_t*)a0_p4952 + (intptr_t)a0_t4953 * (intptr_t)sizeof(double);
double a0_t4954;
__builtin_memcpy(&a0_t4954,a0_p4954,sizeof(a0_t4954));
double a0_t4957 = a0_v4931;
double a0_t4956 = sin(a0_t4957);
double a0_t4958 = a0_t4954*a0_t4956;
double a0_t4959 = a0_t4950+a0_t4958;
double a0_t4960 = a0_t4942*a0_t4959;
double a0_t4961 = a0_t4941+a0_t4960;
__builtin_memcpy(a0_p4935,&a0_t4961,sizeof(a0_t4961));
void *a0_p4963 = (void*)&a0_v4640;
uint32_t a0_t4963;
__builtin_memcpy(&a0_t4963,a0_p4963,sizeof(a0_t4963));
uint32_t a0_t4964 = (uint32_t)(1ULL);
uint32_t a0_t4965 = (uint32_t)((uint64_t)a0_t4963+(uint64_t)a0_t4964);
__builtin_memcpy(a0_p4963,&a0_t4965,sizeof(a0_t4965));
}
}
a0_s4539 a0_t4969 = a0_v4783;
a0_s4634 a0_t4968;__builtin_memset(&a0_t4968,0,sizeof(a0_t4968));
a0_t4968.tag=0U;
a0_t4968.payload.v0.a0_m7333=a0_t4969;
return a0_t4968;
}
static a0_s4634 a0_f4971(uint32_t a0_v4972,double a0_v4973,double a0_v4974,double a0_v4975,double a0_v4976) {
uint32_t a0_t4978 = a0_v4972;
uint32_t a0_t4979 = (uint32_t)(1ULL);
bool a0_t4980 = a0_t4978<a0_t4979;
bool a0_t4984 = a0_t4980;
if (!a0_t4984) {
uint32_t a0_t4981 = a0_v4972;
uint32_t a0_t4982 = (uint32_t)(6ULL);
bool a0_t4983 = a0_t4981>a0_t4982;
a0_t4984 = a0_t4983;
}
if (a0_t4984) {
int32_t a0_t4988 = (int32_t)(401ULL);
a0_s4634 a0_t4987;__builtin_memset(&a0_t4987,0,sizeof(a0_t4987));
a0_t4987.tag=1U;
a0_t4987.payload.v1.a0_m7335=a0_t4988;
return a0_t4987;
}
a0_s2151* a0_t4995;
{
uint32_t a0_t4993 = a0_v4972;
uint32_t a0_t4994 = (uint32_t)(6ULL);
a0_s3179 a0_t4992 = a0_f3176(a0_t4993,a0_t4994);
a0_s3179 a0_v7609 = a0_t4992;
a0_s3179 a0_t7618 = a0_v7609;
uint32_t a0_t7615 = a0_t7618.tag;
uint32_t a0_t7616 = (uint32_t)(1ULL);
bool a0_t7617 = a0_t7615==a0_t7616;
if (a0_t7617) {
a0_s3179 a0_t7621 = a0_v7609;
int32_t a0_t7620 = a0_t7621.payload.v1.a0_m7359;
a0_s4634 a0_t7612;__builtin_memset(&a0_t7612,0,sizeof(a0_t7612));
a0_t7612.tag=1U;
a0_t7612.payload.v1.a0_m7335=a0_t7620;
return a0_t7612;
}
a0_s3179 a0_t7623 = a0_v7609;
a0_s2151* a0_t7622 = a0_t7623.payload.v0.a0_m7357;
a0_t4995 = a0_t7622;goto a0_yield4995;
}
a0_yield4995:;
a0_s2151* a0_v4996 = a0_t4995;
a0_s2151* a0_t4999 = a0_v4996;
double a0_t5000 = a0_v4973;
double a0_t5001 = a0_v4974;
double a0_t5002 = a0_v4975;
double a0_t5003 = a0_v4976;
a0_s4634 a0_t4998 = a0_f4628(a0_t4999,a0_t5000,a0_t5001,a0_t5002,a0_t5003);
a0_s4634 a0_v5004 = a0_t4998;
a0_s2151* a0_t5007 = a0_v4996;
a0_f3156(a0_t5007);
a0_unit a0_t5006 = {};
a0_s4634 a0_t5009 = a0_v5004;
return a0_t5009;
}
static a0_s2177 a0_f2175(uint32_t a0_v2176) {
uint32_t a0_t2179 = a0_v2176;
uint32_t a0_t2180 = (uint32_t)(0ULL);
bool a0_t2181 = a0_t2179==a0_t2180;
bool a0_t2185 = a0_t2181;
if (!a0_t2185) {
uint32_t a0_t2182 = a0_v2176;
uint32_t a0_t2183 = (uint32_t)(62ULL);
bool a0_t2184 = a0_t2182>a0_t2183;
a0_t2185 = a0_t2184;
}
if (a0_t2185) {
int32_t a0_t2189 = a0_c2123;
a0_s2177 a0_t2188;__builtin_memset(&a0_t2188,0,sizeof(a0_t2188));
a0_t2188.tag=1U;
a0_t2188.payload.v1.a0_m7339=a0_t2189;
return a0_t2188;
}
uint64_t a0_t2192 = (uint64_t)(1ULL);
uint64_t a0_t2193 = (uint64_t)a0_t2192;
uint32_t a0_t2194 = a0_v2176;
uint64_t a0_t2195 = (uint64_t)a0_t2194;
uint64_t a0_t2196 = (uint64_t)((uint64_t)a0_t2193<<((uint64_t)a0_t2195 & 63));
uint64_t a0_v2197 = a0_t2196;
uint64_t a0_t2198 = (uint64_t)sizeof(a0_s685);
uint64_t a0_t2199 = (uint64_t)a0_t2198;
uint64_t a0_v2200 = a0_t2199;
uint64_t a0_t2201 = (uint64_t)(18446744073709551615ULL);
uint64_t a0_v2202 = a0_t2201;
uint64_t a0_t2203 = a0_v2197;
uint64_t a0_t2204 = a0_v2202;
uint64_t a0_t2205 = a0_v2200;
uint64_t a0_t2206 = (uint64_t)a0_udiv(a0_t2204,a0_t2205,64,0);
bool a0_t2207 = a0_t2203>a0_t2206;
if (a0_t2207) {
int32_t a0_t2211 = a0_c2127;
a0_s2177 a0_t2210;__builtin_memset(&a0_t2210,0,sizeof(a0_t2210));
a0_t2210.tag=1U;
a0_t2210.payload.v1.a0_m7339=a0_t2211;
return a0_t2210;
}
uint64_t a0_t2216 = a0_v2197;
uint64_t a0_t2217 = a0_v2200;
uint64_t a0_t2218 = (uint64_t)((uint64_t)a0_t2216*(uint64_t)a0_t2217);
a0_s2177 a0_t2215;__builtin_memset(&a0_t2215,0,sizeof(a0_t2215));
a0_t2215.tag=0U;
a0_t2215.payload.v0.a0_m7337=a0_t2218;
return a0_t2215;
}
static a0_s2224 a0_f2220(uint64_t a0_v2221,uint32_t a0_v2222,uint64_t a0_v2223) {
uint64_t a0_t2226 = a0_v2221;
uint64_t a0_t2227 = (uint64_t)(0ULL);
bool a0_t2228 = a0_t2226==a0_t2227;
bool a0_t2232 = a0_t2228;
if (!a0_t2232) {
uint64_t a0_t2229 = a0_v2223;
uint64_t a0_t2230 = (uint64_t)(0ULL);
bool a0_t2231 = a0_t2229==a0_t2230;
a0_t2232 = a0_t2231;
}
bool a0_t2236 = a0_t2232;
if (!a0_t2236) {
uint32_t a0_t2233 = a0_v2222;
uint32_t a0_t2234 = (uint32_t)(0ULL);
bool a0_t2235 = a0_t2233==a0_t2234;
a0_t2236 = a0_t2235;
}
bool a0_t2240 = a0_t2236;
if (!a0_t2240) {
uint32_t a0_t2237 = a0_v2222;
uint32_t a0_t2238 = (uint32_t)(62ULL);
bool a0_t2239 = a0_t2237>a0_t2238;
a0_t2240 = a0_t2239;
}
if (a0_t2240) {
int32_t a0_t2244 = a0_c2123;
a0_s2224 a0_t2243;__builtin_memset(&a0_t2243,0,sizeof(a0_t2243));
a0_t2243.tag=1U;
a0_t2243.payload.v1.a0_m7343=a0_t2244;
return a0_t2243;
}
uint32_t a0_t2247 = a0_v2222;
uint32_t a0_t2248 = (uint32_t)(24ULL);
bool a0_t2249 = a0_t2247>a0_t2248;
if (a0_t2249) {
int32_t a0_t2253 = a0_c2127;
a0_s2224 a0_t2252;__builtin_memset(&a0_t2252,0,sizeof(a0_t2252));
a0_t2252.tag=1U;
a0_t2252.payload.v1.a0_m7343=a0_t2253;
return a0_t2252;
}
uint64_t a0_t2258 = a0_v2221;
uint32_t a0_t2259 = a0_v2222;
uint64_t a0_t2260 = a0_v2223;
a0_s2224 a0_t2257 = a0_f2291(a0_t2258,a0_t2259,a0_t2260);
return a0_t2257;
}
static a0_s2224 a0_f2262(uint64_t a0_v2263,uint32_t a0_v2264,uint64_t a0_v2265) {
uint32_t a0_t2267 = a0_v2264;
uint32_t a0_t2268 = (uint32_t)(31ULL);
bool a0_t2269 = a0_t2267>a0_t2268;
if (a0_t2269) {
int32_t a0_t2273 = a0_c2127;
a0_s2224 a0_t2272;__builtin_memset(&a0_t2272,0,sizeof(a0_t2272));
a0_t2272.tag=1U;
a0_t2272.payload.v1.a0_m7343=a0_t2273;
return a0_t2272;
}
a0_s2157* a0_t2281;
{
uint64_t a0_t2278 = a0_v2263;
uint32_t a0_t2279 = a0_v2264;
uint64_t a0_t2280 = a0_v2265;
a0_s2224 a0_t2277 = a0_f2291(a0_t2278,a0_t2279,a0_t2280);
a0_s2224 a0_v7658 = a0_t2277;
a0_s2224 a0_t7667 = a0_v7658;
uint32_t a0_t7664 = a0_t7667.tag;
uint32_t a0_t7665 = (uint32_t)(1ULL);
bool a0_t7666 = a0_t7664==a0_t7665;
if (a0_t7666) {
a0_s2224 a0_t7670 = a0_v7658;
int32_t a0_t7669 = a0_t7670.payload.v1.a0_m7343;
a0_s2224 a0_t7661;__builtin_memset(&a0_t7661,0,sizeof(a0_t7661));
a0_t7661.tag=1U;
a0_t7661.payload.v1.a0_m7343=a0_t7669;
return a0_t7661;
}
a0_s2224 a0_t7672 = a0_v7658;
a0_s2157* a0_t7671 = a0_t7672.payload.v0.a0_m7341;
a0_t2281 = a0_t7671;goto a0_yield2281;
}
a0_yield2281:;
a0_s2157* a0_v2282 = a0_t2281;
a0_s2157* a0_t2283 = a0_v2282;
void *a0_p2284 = (uint8_t*)a0_t2283 + 20ULL;
uint32_t a0_t2285 = a0_v2264;
__builtin_memcpy(a0_p2284,&a0_t2285,sizeof(a0_t2285));
a0_s2157* a0_t2289 = a0_v2282;
a0_s2224 a0_t2288;__builtin_memset(&a0_t2288,0,sizeof(a0_t2288));
a0_t2288.tag=0U;
a0_t2288.payload.v0.a0_m7341=a0_t2289;
return a0_t2288;
}
static a0_s2224 a0_f2291(uint64_t a0_v2292,uint32_t a0_v2293,uint64_t a0_v2294) {
uint64_t a0_t2296 = a0_v2292;
uint64_t a0_t2297 = (uint64_t)(0ULL);
bool a0_t2298 = a0_t2296==a0_t2297;
bool a0_t2302 = a0_t2298;
if (!a0_t2302) {
uint64_t a0_t2299 = a0_v2294;
uint64_t a0_t2300 = (uint64_t)(0ULL);
bool a0_t2301 = a0_t2299==a0_t2300;
a0_t2302 = a0_t2301;
}
bool a0_t2306 = a0_t2302;
if (!a0_t2306) {
uint32_t a0_t2303 = a0_v2293;
uint32_t a0_t2304 = (uint32_t)(0ULL);
bool a0_t2305 = a0_t2303==a0_t2304;
a0_t2306 = a0_t2305;
}
if (a0_t2306) {
int32_t a0_t2310 = a0_c2123;
a0_s2224 a0_t2309;__builtin_memset(&a0_t2309,0,sizeof(a0_t2309));
a0_t2309.tag=1U;
a0_t2309.payload.v1.a0_m7343=a0_t2310;
return a0_t2309;
}
uint32_t a0_t2313 = a0_v2293;
uint32_t a0_t2314 = (uint32_t)(4096ULL);
bool a0_t2315 = a0_t2313>a0_t2314;
if (a0_t2315) {
int32_t a0_t2319 = a0_c2127;
a0_s2224 a0_t2318;__builtin_memset(&a0_t2318,0,sizeof(a0_t2318));
a0_t2318.tag=1U;
a0_t2318.payload.v1.a0_m7343=a0_t2319;
return a0_t2318;
}
uint64_t a0_t2324 = (uint64_t)sizeof(a0_s2157);
uint64_t a0_t2325 = (uint64_t)a0_t2324;
void* a0_t2323 = a0_f1136(a0_t2325);
a0_s2157* a0_t2326 = (a0_s2157*)a0_t2323;
a0_s2157* a0_v2327 = a0_t2326;
a0_s2157* a0_t2328 = a0_v2327;
uint64_t a0_t2329 = (uint64_t)(0ULL);
a0_s2157* a0_t2330 = (a0_s2157*)(uintptr_t)a0_t2329;
bool a0_t2331 = a0_t2328==a0_t2330;
if (a0_t2331) {
int32_t a0_t2335 = a0_c2125;
a0_s2224 a0_t2334;__builtin_memset(&a0_t2334,0,sizeof(a0_t2334));
a0_t2334.tag=1U;
a0_t2334.payload.v1.a0_m7343=a0_t2335;
return a0_t2334;
}
a0_s2157* a0_t2338 = a0_v2327;
void *a0_p2339 = (uint8_t*)a0_t2338 + 0ULL;
uint64_t a0_t2340 = a0_v2292;
__builtin_memcpy(a0_p2339,&a0_t2340,sizeof(a0_t2340));
a0_s2157* a0_t2342 = a0_v2327;
void *a0_p2343 = (uint8_t*)a0_t2342 + 8ULL;
uint64_t a0_t2344 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p2343,&a0_t2344,sizeof(a0_t2344));
a0_s2157* a0_t2346 = a0_v2327;
void *a0_p2347 = (uint8_t*)a0_t2346 + 16ULL;
uint32_t a0_t2348 = a0_v2293;
__builtin_memcpy(a0_p2347,&a0_t2348,sizeof(a0_t2348));
a0_s2157* a0_t2350 = a0_v2327;
void *a0_p2351 = (uint8_t*)a0_t2350 + 20ULL;
uint32_t a0_t2352 = (uint32_t)(24ULL);
__builtin_memcpy(a0_p2351,&a0_t2352,sizeof(a0_t2352));
a0_s2157* a0_t2354 = a0_v2327;
void *a0_p2355 = (uint8_t*)a0_t2354 + 24ULL;
uint64_t a0_t2356 = a0_v2294;
__builtin_memcpy(a0_p2355,&a0_t2356,sizeof(a0_t2356));
a0_s2157* a0_t2358 = a0_v2327;
void *a0_p2359 = (uint8_t*)a0_t2358 + 32ULL;
uint64_t a0_t2360 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p2359,&a0_t2360,sizeof(a0_t2360));
a0_s2157* a0_t2362 = a0_v2327;
void *a0_p2363 = (uint8_t*)a0_t2362 + 40ULL;
uint64_t a0_t2364 = (uint64_t)(1ULL);
__builtin_memcpy(a0_p2363,&a0_t2364,sizeof(a0_t2364));
a0_s2157* a0_t2366 = a0_v2327;
void *a0_p2367 = (uint8_t*)a0_t2366 + 48ULL;
bool a0_t2368 = false;
__builtin_memcpy(a0_p2367,&a0_t2368,sizeof(a0_t2368));
a0_s2157* a0_t2370 = a0_v2327;
void *a0_p2371 = (uint8_t*)a0_t2370 + 56ULL;
uint64_t a0_t2372 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p2371,&a0_t2372,sizeof(a0_t2372));
a0_s2157* a0_t2376 = a0_v2327;
a0_s2224 a0_t2375;__builtin_memset(&a0_t2375,0,sizeof(a0_t2375));
a0_t2375.tag=0U;
a0_t2375.payload.v0.a0_m7341=a0_t2376;
return a0_t2375;
}
static void a0_f2378(a0_s2157* a0_v2379) {
a0_s2157* a0_t2381 = a0_v2379;
uint64_t a0_t2382 = (uint64_t)(0ULL);
a0_s2157* a0_t2383 = (a0_s2157*)(uintptr_t)a0_t2382;
bool a0_t2384 = a0_t2381==a0_t2383;
if (a0_t2384) {
return;
}
a0_s2157* a0_t2388 = a0_v2379;
void *a0_p2389 = (uint8_t*)a0_t2388 + 48ULL;
bool a0_t2389;
__builtin_memcpy(&a0_t2389,a0_p2389,sizeof(a0_t2389));
if (a0_t2389) {
return;
}
a0_s2157* a0_t2393 = a0_v2379;
void *a0_p2394 = (uint8_t*)a0_t2393 + 48ULL;
bool a0_t2395 = true;
__builtin_memcpy(a0_p2394,&a0_t2395,sizeof(a0_t2395));
a0_s2157* a0_t2397 = a0_v2379;
void *a0_p2398 = (uint8_t*)a0_t2397 + 40ULL;
a0_s2157* a0_t2399 = a0_v2379;
void *a0_p2400 = (uint8_t*)a0_t2399 + 40ULL;
uint64_t a0_t2400;
__builtin_memcpy(&a0_t2400,a0_p2400,sizeof(a0_t2400));
uint64_t a0_t2401 = (uint64_t)(1ULL);
uint64_t a0_t2402 = (uint64_t)((uint64_t)a0_t2400-(uint64_t)a0_t2401);
__builtin_memcpy(a0_p2398,&a0_t2402,sizeof(a0_t2402));
a0_s2157* a0_t2404 = a0_v2379;
void *a0_p2405 = (uint8_t*)a0_t2404 + 40ULL;
uint64_t a0_t2405;
__builtin_memcpy(&a0_t2405,a0_p2405,sizeof(a0_t2405));
uint64_t a0_t2406 = (uint64_t)(0ULL);
bool a0_t2407 = a0_t2405==a0_t2406;
if (a0_t2407) {
a0_s2157* a0_t2411 = a0_v2379;
void* a0_t2412 = (void*)a0_t2411;
free(a0_t2412);
a0_unit a0_t2410 = {};
}
}
static a0_s2419 a0_f2415(a0_s2157* a0_v2416,uint32_t a0_v2417) {
a0_s2157* a0_t2421 = a0_v2416;
uint64_t a0_t2422 = (uint64_t)(0ULL);
a0_s2157* a0_t2423 = (a0_s2157*)(uintptr_t)a0_t2422;
bool a0_t2424 = a0_t2421==a0_t2423;
bool a0_t2428 = a0_t2424;
if (!a0_t2428) {
uint32_t a0_t2425 = a0_v2417;
uint32_t a0_t2426 = (uint32_t)(0ULL);
bool a0_t2427 = a0_t2425==a0_t2426;
a0_t2428 = a0_t2427;
}
bool a0_t2432 = a0_t2428;
if (!a0_t2432) {
uint32_t a0_t2429 = a0_v2417;
uint32_t a0_t2430 = (uint32_t)(62ULL);
bool a0_t2431 = a0_t2429>a0_t2430;
a0_t2432 = a0_t2431;
}
if (a0_t2432) {
int32_t a0_t2436 = a0_c2123;
a0_s2419 a0_t2435;__builtin_memset(&a0_t2435,0,sizeof(a0_t2435));
a0_t2435.tag=1U;
a0_t2435.payload.v1.a0_m7347=a0_t2436;
return a0_t2435;
}
a0_s2157* a0_t2439 = a0_v2416;
void *a0_p2440 = (uint8_t*)a0_t2439 + 48ULL;
bool a0_t2440;
__builtin_memcpy(&a0_t2440,a0_p2440,sizeof(a0_t2440));
if (a0_t2440) {
int32_t a0_t2444 = a0_c2129;
a0_s2419 a0_t2443;__builtin_memset(&a0_t2443,0,sizeof(a0_t2443));
a0_t2443.tag=1U;
a0_t2443.payload.v1.a0_m7347=a0_t2444;
return a0_t2443;
}
uint32_t a0_t2447 = a0_v2417;
a0_s2157* a0_t2448 = a0_v2416;
void *a0_p2449 = (uint8_t*)a0_t2448 + 16ULL;
uint32_t a0_t2449;
__builtin_memcpy(&a0_t2449,a0_p2449,sizeof(a0_t2449));
bool a0_t2450 = a0_t2447>a0_t2449;
bool a0_t2455 = a0_t2450;
if (!a0_t2455) {
uint32_t a0_t2451 = a0_v2417;
a0_s2157* a0_t2452 = a0_v2416;
void *a0_p2453 = (uint8_t*)a0_t2452 + 20ULL;
uint32_t a0_t2453;
__builtin_memcpy(&a0_t2453,a0_p2453,sizeof(a0_t2453));
bool a0_t2454 = a0_t2451>a0_t2453;
a0_t2455 = a0_t2454;
}
bool a0_t2461 = a0_t2455;
if (!a0_t2461) {
a0_s2157* a0_t2456 = a0_v2416;
void *a0_p2457 = (uint8_t*)a0_t2456 + 32ULL;
uint64_t a0_t2457;
__builtin_memcpy(&a0_t2457,a0_p2457,sizeof(a0_t2457));
a0_s2157* a0_t2458 = a0_v2416;
void *a0_p2459 = (uint8_t*)a0_t2458 + 24ULL;
uint64_t a0_t2459;
__builtin_memcpy(&a0_t2459,a0_p2459,sizeof(a0_t2459));
bool a0_t2460 = a0_t2457>=a0_t2459;
a0_t2461 = a0_t2460;
}
if (a0_t2461) {
int32_t a0_t2465 = a0_c2127;
a0_s2419 a0_t2464;__builtin_memset(&a0_t2464,0,sizeof(a0_t2464));
a0_t2464.tag=1U;
a0_t2464.payload.v1.a0_m7347=a0_t2465;
return a0_t2464;
}
uint64_t a0_t2471;
{
uint32_t a0_t2470 = a0_v2417;
a0_s2177 a0_t2469 = a0_f2175(a0_t2470);
a0_s2177 a0_v7673 = a0_t2469;
a0_s2177 a0_t7682 = a0_v7673;
uint32_t a0_t7679 = a0_t7682.tag;
uint32_t a0_t7680 = (uint32_t)(1ULL);
bool a0_t7681 = a0_t7679==a0_t7680;
if (a0_t7681) {
a0_s2177 a0_t7685 = a0_v7673;
int32_t a0_t7684 = a0_t7685.payload.v1.a0_m7339;
a0_s2419 a0_t7676;__builtin_memset(&a0_t7676,0,sizeof(a0_t7676));
a0_t7676.tag=1U;
a0_t7676.payload.v1.a0_m7347=a0_t7684;
return a0_t7676;
}
a0_s2177 a0_t7687 = a0_v7673;
uint64_t a0_t7686 = a0_t7687.payload.v0.a0_m7337;
a0_t2471 = a0_t7686;goto a0_yield2471;
}
a0_yield2471:;
uint64_t a0_v2472 = a0_t2471;
uint64_t a0_t2473 = a0_v2472;
a0_s2157* a0_t2474 = a0_v2416;
void *a0_p2475 = (uint8_t*)a0_t2474 + 0ULL;
uint64_t a0_t2475;
__builtin_memcpy(&a0_t2475,a0_p2475,sizeof(a0_t2475));
a0_s2157* a0_t2476 = a0_v2416;
void *a0_p2477 = (uint8_t*)a0_t2476 + 8ULL;
uint64_t a0_t2477;
__builtin_memcpy(&a0_t2477,a0_p2477,sizeof(a0_t2477));
uint64_t a0_t2478 = (uint64_t)((uint64_t)a0_t2475-(uint64_t)a0_t2477);
bool a0_t2479 = a0_t2473>a0_t2478;
if (a0_t2479) {
int32_t a0_t2483 = a0_c2127;
a0_s2419 a0_t2482;__builtin_memset(&a0_t2482,0,sizeof(a0_t2482));
a0_t2482.tag=1U;
a0_t2482.payload.v1.a0_m7347=a0_t2483;
return a0_t2482;
}
a0_s2151* a0_t2489;
{
uint32_t a0_t2488 = a0_v2417;
a0_s3179 a0_t2487 = a0_f3211(a0_t2488);
a0_s3179 a0_v7688 = a0_t2487;
a0_s3179 a0_t7697 = a0_v7688;
uint32_t a0_t7694 = a0_t7697.tag;
uint32_t a0_t7695 = (uint32_t)(1ULL);
bool a0_t7696 = a0_t7694==a0_t7695;
if (a0_t7696) {
a0_s3179 a0_t7700 = a0_v7688;
int32_t a0_t7699 = a0_t7700.payload.v1.a0_m7359;
a0_s2419 a0_t7691;__builtin_memset(&a0_t7691,0,sizeof(a0_t7691));
a0_t7691.tag=1U;
a0_t7691.payload.v1.a0_m7347=a0_t7699;
return a0_t7691;
}
a0_s3179 a0_t7702 = a0_v7688;
a0_s2151* a0_t7701 = a0_t7702.payload.v0.a0_m7357;
a0_t2489 = a0_t7701;goto a0_yield2489;
}
a0_yield2489:;
a0_s2151* a0_v2490 = a0_t2489;
uint64_t a0_t2493 = (uint64_t)sizeof(a0_s2168);
uint64_t a0_t2494 = (uint64_t)a0_t2493;
void* a0_t2492 = a0_f1136(a0_t2494);
a0_s2168* a0_t2495 = (a0_s2168*)a0_t2492;
a0_s2168* a0_v2496 = a0_t2495;
a0_s2168* a0_t2497 = a0_v2496;
uint64_t a0_t2498 = (uint64_t)(0ULL);
a0_s2168* a0_t2499 = (a0_s2168*)(uintptr_t)a0_t2498;
bool a0_t2500 = a0_t2497==a0_t2499;
if (a0_t2500) {
a0_s2151* a0_t2504 = a0_v2490;
a0_f3156(a0_t2504);
a0_unit a0_t2503 = {};
int32_t a0_t2508 = a0_c2125;
a0_s2419 a0_t2507;__builtin_memset(&a0_t2507,0,sizeof(a0_t2507));
a0_t2507.tag=1U;
a0_t2507.payload.v1.a0_m7347=a0_t2508;
return a0_t2507;
}
a0_s2168* a0_t2511 = a0_v2496;
void *a0_p2512 = (uint8_t*)a0_t2511 + 0ULL;
a0_s2151* a0_t2513 = a0_v2490;
__builtin_memcpy(a0_p2512,&a0_t2513,sizeof(a0_t2513));
a0_s2168* a0_t2515 = a0_v2496;
void *a0_p2516 = (uint8_t*)a0_t2515 + 8ULL;
a0_s2157* a0_t2517 = a0_v2416;
__builtin_memcpy(a0_p2516,&a0_t2517,sizeof(a0_t2517));
a0_s2168* a0_t2519 = a0_v2496;
void *a0_p2520 = (uint8_t*)a0_t2519 + 16ULL;
uint64_t a0_t2521 = a0_v2472;
__builtin_memcpy(a0_p2520,&a0_t2521,sizeof(a0_t2521));
a0_s2157* a0_t2525 = a0_v2416;
uint64_t a0_t2526 = a0_v2472;
a0_f2563(a0_t2525,a0_t2526);
a0_unit a0_t2524 = {};
a0_s2168* a0_t2530 = a0_v2496;
a0_s2419 a0_t2529;__builtin_memset(&a0_t2529,0,sizeof(a0_t2529));
a0_t2529.tag=0U;
a0_t2529.payload.v0.a0_m7345=a0_t2530;
return a0_t2529;
}
static void a0_f2532(a0_s2168* a0_v2533) {
a0_s2168* a0_t2535 = a0_v2533;
uint64_t a0_t2536 = (uint64_t)(0ULL);
a0_s2168* a0_t2537 = (a0_s2168*)(uintptr_t)a0_t2536;
bool a0_t2538 = a0_t2535==a0_t2537;
if (a0_t2538) {
return;
}
a0_s2168* a0_t2542 = a0_v2533;
void *a0_p2543 = (uint8_t*)a0_t2542 + 8ULL;
a0_s2157* a0_t2543;
__builtin_memcpy(&a0_t2543,a0_p2543,sizeof(a0_t2543));
a0_s2157* a0_v2544 = a0_t2543;
a0_s2168* a0_t2545 = a0_v2533;
void *a0_p2546 = (uint8_t*)a0_t2545 + 16ULL;
uint64_t a0_t2546;
__builtin_memcpy(&a0_t2546,a0_p2546,sizeof(a0_t2546));
uint64_t a0_v2547 = a0_t2546;
a0_s2168* a0_t2550 = a0_v2533;
void *a0_p2551 = (uint8_t*)a0_t2550 + 0ULL;
a0_s2151* a0_t2551;
__builtin_memcpy(&a0_t2551,a0_p2551,sizeof(a0_t2551));
a0_f3156(a0_t2551);
a0_unit a0_t2549 = {};
a0_s2168* a0_t2555 = a0_v2533;
void* a0_t2556 = (void*)a0_t2555;
free(a0_t2556);
a0_unit a0_t2554 = {};
a0_s2157* a0_t2560 = a0_v2544;
uint64_t a0_t2561 = a0_v2547;
a0_f2591(a0_t2560,a0_t2561);
a0_unit a0_t2559 = {};
}
static void a0_f2563(a0_s2157* a0_v2564,uint64_t a0_v2565) {
a0_s2157* a0_t2567 = a0_v2564;
void *a0_p2568 = (uint8_t*)a0_t2567 + 8ULL;
uint64_t a0_t2568;
__builtin_memcpy(&a0_t2568,a0_p2568,sizeof(a0_t2568));
uint64_t a0_t2569 = a0_v2565;
uint64_t a0_t2570 = (uint64_t)((uint64_t)a0_t2568+(uint64_t)a0_t2569);
__builtin_memcpy(a0_p2568,&a0_t2570,sizeof(a0_t2570));
a0_s2157* a0_t2571 = a0_v2564;
void *a0_p2572 = (uint8_t*)a0_t2571 + 32ULL;
uint64_t a0_t2572;
__builtin_memcpy(&a0_t2572,a0_p2572,sizeof(a0_t2572));
uint64_t a0_t2573 = (uint64_t)(1ULL);
uint64_t a0_t2574 = (uint64_t)((uint64_t)a0_t2572+(uint64_t)a0_t2573);
__builtin_memcpy(a0_p2572,&a0_t2574,sizeof(a0_t2574));
a0_s2157* a0_t2575 = a0_v2564;
void *a0_p2576 = (uint8_t*)a0_t2575 + 40ULL;
uint64_t a0_t2576;
__builtin_memcpy(&a0_t2576,a0_p2576,sizeof(a0_t2576));
uint64_t a0_t2577 = (uint64_t)(1ULL);
uint64_t a0_t2578 = (uint64_t)((uint64_t)a0_t2576+(uint64_t)a0_t2577);
__builtin_memcpy(a0_p2576,&a0_t2578,sizeof(a0_t2578));
a0_s2157* a0_t2579 = a0_v2564;
void *a0_p2580 = (uint8_t*)a0_t2579 + 56ULL;
uint64_t a0_t2580;
__builtin_memcpy(&a0_t2580,a0_p2580,sizeof(a0_t2580));
a0_s2157* a0_t2581 = a0_v2564;
void *a0_p2582 = (uint8_t*)a0_t2581 + 8ULL;
uint64_t a0_t2582;
__builtin_memcpy(&a0_t2582,a0_p2582,sizeof(a0_t2582));
bool a0_t2583 = a0_t2580<a0_t2582;
if (a0_t2583) {
a0_s2157* a0_t2585 = a0_v2564;
void *a0_p2586 = (uint8_t*)a0_t2585 + 56ULL;
a0_s2157* a0_t2587 = a0_v2564;
void *a0_p2588 = (uint8_t*)a0_t2587 + 8ULL;
uint64_t a0_t2588;
__builtin_memcpy(&a0_t2588,a0_p2588,sizeof(a0_t2588));
__builtin_memcpy(a0_p2586,&a0_t2588,sizeof(a0_t2588));
}
}
static void a0_f2591(a0_s2157* a0_v2592,uint64_t a0_v2593) {
a0_s2157* a0_t2595 = a0_v2592;
void *a0_p2596 = (uint8_t*)a0_t2595 + 8ULL;
uint64_t a0_t2596;
__builtin_memcpy(&a0_t2596,a0_p2596,sizeof(a0_t2596));
uint64_t a0_t2597 = a0_v2593;
uint64_t a0_t2598 = (uint64_t)((uint64_t)a0_t2596-(uint64_t)a0_t2597);
__builtin_memcpy(a0_p2596,&a0_t2598,sizeof(a0_t2598));
a0_s2157* a0_t2599 = a0_v2592;
void *a0_p2600 = (uint8_t*)a0_t2599 + 32ULL;
uint64_t a0_t2600;
__builtin_memcpy(&a0_t2600,a0_p2600,sizeof(a0_t2600));
uint64_t a0_t2601 = (uint64_t)(1ULL);
uint64_t a0_t2602 = (uint64_t)((uint64_t)a0_t2600-(uint64_t)a0_t2601);
__builtin_memcpy(a0_p2600,&a0_t2602,sizeof(a0_t2602));
a0_s2157* a0_t2603 = a0_v2592;
void *a0_p2604 = (uint8_t*)a0_t2603 + 40ULL;
uint64_t a0_t2604;
__builtin_memcpy(&a0_t2604,a0_p2604,sizeof(a0_t2604));
uint64_t a0_t2605 = (uint64_t)(1ULL);
uint64_t a0_t2606 = (uint64_t)((uint64_t)a0_t2604-(uint64_t)a0_t2605);
__builtin_memcpy(a0_p2604,&a0_t2606,sizeof(a0_t2606));
a0_s2157* a0_t2607 = a0_v2592;
void *a0_p2608 = (uint8_t*)a0_t2607 + 40ULL;
uint64_t a0_t2608;
__builtin_memcpy(&a0_t2608,a0_p2608,sizeof(a0_t2608));
uint64_t a0_t2609 = (uint64_t)(0ULL);
bool a0_t2610 = a0_t2608==a0_t2609;
if (a0_t2610) {
a0_s2157* a0_t2614 = a0_v2592;
void* a0_t2615 = (void*)a0_t2614;
free(a0_t2615);
a0_unit a0_t2613 = {};
}
}
static a0_s2628 a0_f2623(a0_s2157* a0_v2624,uint32_t a0_v2625,uint64_t a0_v2626) {
a0_s2157* a0_t2630 = a0_v2624;
uint64_t a0_t2631 = (uint64_t)(0ULL);
a0_s2157* a0_t2632 = (a0_s2157*)(uintptr_t)a0_t2631;
bool a0_t2633 = a0_t2630==a0_t2632;
bool a0_t2637 = a0_t2633;
if (!a0_t2637) {
uint32_t a0_t2634 = a0_v2625;
uint32_t a0_t2635 = (uint32_t)(0ULL);
bool a0_t2636 = a0_t2634==a0_t2635;
a0_t2637 = a0_t2636;
}
bool a0_t2641 = a0_t2637;
if (!a0_t2641) {
uint64_t a0_t2638 = a0_v2626;
uint64_t a0_t2639 = (uint64_t)(0ULL);
bool a0_t2640 = a0_t2638==a0_t2639;
a0_t2641 = a0_t2640;
}
if (a0_t2641) {
int32_t a0_t2645 = a0_c2123;
a0_s2628 a0_t2644;__builtin_memset(&a0_t2644,0,sizeof(a0_t2644));
a0_t2644.tag=1U;
a0_t2644.payload.v1.a0_m7351=a0_t2645;
return a0_t2644;
}
a0_s2157* a0_t2648 = a0_v2624;
void *a0_p2649 = (uint8_t*)a0_t2648 + 48ULL;
bool a0_t2649;
__builtin_memcpy(&a0_t2649,a0_p2649,sizeof(a0_t2649));
if (a0_t2649) {
int32_t a0_t2653 = a0_c2129;
a0_s2628 a0_t2652;__builtin_memset(&a0_t2652,0,sizeof(a0_t2652));
a0_t2652.tag=1U;
a0_t2652.payload.v1.a0_m7351=a0_t2653;
return a0_t2652;
}
uint32_t a0_t2656 = a0_v2625;
a0_s2157* a0_t2657 = a0_v2624;
void *a0_p2658 = (uint8_t*)a0_t2657 + 16ULL;
uint32_t a0_t2658;
__builtin_memcpy(&a0_t2658,a0_p2658,sizeof(a0_t2658));
bool a0_t2659 = a0_t2656>a0_t2658;
bool a0_t2665 = a0_t2659;
if (!a0_t2665) {
a0_s2157* a0_t2660 = a0_v2624;
void *a0_p2661 = (uint8_t*)a0_t2660 + 32ULL;
uint64_t a0_t2661;
__builtin_memcpy(&a0_t2661,a0_p2661,sizeof(a0_t2661));
a0_s2157* a0_t2662 = a0_v2624;
void *a0_p2663 = (uint8_t*)a0_t2662 + 24ULL;
uint64_t a0_t2663;
__builtin_memcpy(&a0_t2663,a0_p2663,sizeof(a0_t2663));
bool a0_t2664 = a0_t2661>=a0_t2663;
a0_t2665 = a0_t2664;
}
bool a0_t2673 = a0_t2665;
if (!a0_t2673) {
uint64_t a0_t2666 = a0_v2626;
a0_s2157* a0_t2667 = a0_v2624;
void *a0_p2668 = (uint8_t*)a0_t2667 + 0ULL;
uint64_t a0_t2668;
__builtin_memcpy(&a0_t2668,a0_p2668,sizeof(a0_t2668));
a0_s2157* a0_t2669 = a0_v2624;
void *a0_p2670 = (uint8_t*)a0_t2669 + 8ULL;
uint64_t a0_t2670;
__builtin_memcpy(&a0_t2670,a0_p2670,sizeof(a0_t2670));
uint64_t a0_t2671 = (uint64_t)((uint64_t)a0_t2668-(uint64_t)a0_t2670);
bool a0_t2672 = a0_t2666>a0_t2671;
a0_t2673 = a0_t2672;
}
bool a0_t2677 = a0_t2673;
if (!a0_t2677) {
uint64_t a0_t2674 = a0_v2626;
uint64_t a0_t2675 = a0_c2139;
bool a0_t2676 = a0_t2674>a0_t2675;
a0_t2677 = a0_t2676;
}
if (a0_t2677) {
int32_t a0_t2681 = a0_c2127;
a0_s2628 a0_t2680;__builtin_memset(&a0_t2680,0,sizeof(a0_t2680));
a0_t2680.tag=1U;
a0_t2680.payload.v1.a0_m7351=a0_t2681;
return a0_t2680;
}
uint64_t a0_t2686 = (uint64_t)sizeof(a0_s2618);
uint64_t a0_t2687 = (uint64_t)a0_t2686;
void* a0_t2685 = a0_f1136(a0_t2687);
a0_s2618* a0_t2688 = (a0_s2618*)a0_t2685;
a0_s2618* a0_v2689 = a0_t2688;
a0_s2618* a0_t2690 = a0_v2689;
uint64_t a0_t2691 = (uint64_t)(0ULL);
a0_s2618* a0_t2692 = (a0_s2618*)(uintptr_t)a0_t2691;
bool a0_t2693 = a0_t2690==a0_t2692;
if (a0_t2693) {
int32_t a0_t2697 = a0_c2125;
a0_s2628 a0_t2696;__builtin_memset(&a0_t2696,0,sizeof(a0_t2696));
a0_t2696.tag=1U;
a0_t2696.payload.v1.a0_m7351=a0_t2697;
return a0_t2696;
}
a0_s2618* a0_t2700 = a0_v2689;
void *a0_p2701 = (uint8_t*)a0_t2700 + 16ULL;
uint64_t a0_t2704 = (uint64_t)(1ULL);
uint64_t a0_t2705 = a0_v2626;
void* a0_t2703 = a0_f1153(a0_t2704,a0_t2705);
__builtin_memcpy(a0_p2701,&a0_t2703,sizeof(a0_t2703));
a0_s2618* a0_t2707 = a0_v2689;
void *a0_p2708 = (uint8_t*)a0_t2707 + 16ULL;
void* a0_t2708;
__builtin_memcpy(&a0_t2708,a0_p2708,sizeof(a0_t2708));
uint64_t a0_t2709 = (uint64_t)(0ULL);
void* a0_t2710 = (void*)(uintptr_t)a0_t2709;
bool a0_t2711 = a0_t2708==a0_t2710;
if (a0_t2711) {
a0_s2618* a0_t2715 = a0_v2689;
void* a0_t2716 = (void*)a0_t2715;
free(a0_t2716);
a0_unit a0_t2714 = {};
int32_t a0_t2720 = a0_c2125;
a0_s2628 a0_t2719;__builtin_memset(&a0_t2719,0,sizeof(a0_t2719));
a0_t2719.tag=1U;
a0_t2719.payload.v1.a0_m7351=a0_t2720;
return a0_t2719;
}
a0_s2618* a0_t2723 = a0_v2689;
void *a0_p2724 = (uint8_t*)a0_t2723 + 8ULL;
uint64_t a0_t2725 = a0_v2626;
__builtin_memcpy(a0_p2724,&a0_t2725,sizeof(a0_t2725));
a0_s2618* a0_t2727 = a0_v2689;
void *a0_p2728 = (uint8_t*)a0_t2727 + 0ULL;
a0_s2157* a0_t2729 = a0_v2624;
__builtin_memcpy(a0_p2728,&a0_t2729,sizeof(a0_t2729));
a0_s2157* a0_t2733 = a0_v2624;
uint64_t a0_t2734 = a0_v2626;
a0_f2563(a0_t2733,a0_t2734);
a0_unit a0_t2732 = {};
a0_s2618* a0_t2738 = a0_v2689;
a0_s2628 a0_t2737;__builtin_memset(&a0_t2737,0,sizeof(a0_t2737));
a0_t2737.tag=0U;
a0_t2737.payload.v0.a0_m7349=a0_t2738;
return a0_t2737;
}
static void a0_f2740(a0_s2618* a0_v2741) {
a0_s2618* a0_t2743 = a0_v2741;
uint64_t a0_t2744 = (uint64_t)(0ULL);
a0_s2618* a0_t2745 = (a0_s2618*)(uintptr_t)a0_t2744;
bool a0_t2746 = a0_t2743==a0_t2745;
if (a0_t2746) {
return;
}
a0_s2618* a0_t2752 = a0_v2741;
void *a0_p2753 = (uint8_t*)a0_t2752 + 16ULL;
void* a0_t2753;
__builtin_memcpy(&a0_t2753,a0_p2753,sizeof(a0_t2753));
free(a0_t2753);
a0_unit a0_t2751 = {};
a0_s2618* a0_t2757 = a0_v2741;
void *a0_p2758 = (uint8_t*)a0_t2757 + 0ULL;
a0_s2157* a0_t2758;
__builtin_memcpy(&a0_t2758,a0_p2758,sizeof(a0_t2758));
a0_s2618* a0_t2759 = a0_v2741;
void *a0_p2760 = (uint8_t*)a0_t2759 + 8ULL;
uint64_t a0_t2760;
__builtin_memcpy(&a0_t2760,a0_p2760,sizeof(a0_t2760));
a0_f2591(a0_t2758,a0_t2760);
a0_unit a0_t2756 = {};
a0_s2618* a0_t2764 = a0_v2741;
void* a0_t2765 = (void*)a0_t2764;
free(a0_t2765);
a0_unit a0_t2763 = {};
}
static a0_s2419 a0_f2767(a0_s2146* a0_v2769,a0_s2157* a0_v2770) {
a0_s2146* a0_t2774 = a0_v2769;
bool a0_t2773 = a0_f3115(a0_t2774);
bool a0_t2775 = !a0_t2773;
if (a0_t2775) {
int32_t a0_t2779 = a0_c2123;
a0_s2419 a0_t2778;__builtin_memset(&a0_t2778,0,sizeof(a0_t2778));
a0_t2778.tag=1U;
a0_t2778.payload.v1.a0_m7347=a0_t2779;
return a0_t2778;
}
a0_s2168* a0_t2787;
{
a0_s2157* a0_t2784 = a0_v2770;
a0_s2146* a0_t2785 = a0_v2769;
void *a0_p2786 = (uint8_t*)a0_t2785 + 0ULL;
uint32_t a0_t2786;
__builtin_memcpy(&a0_t2786,a0_p2786,sizeof(a0_t2786));
a0_s2419 a0_t2783 = a0_f2415(a0_t2784,a0_t2786);
a0_s2419 a0_v7709 = a0_t2783;
a0_s2419 a0_t7718 = a0_v7709;
uint32_t a0_t7715 = a0_t7718.tag;
uint32_t a0_t7716 = (uint32_t)(1ULL);
bool a0_t7717 = a0_t7715==a0_t7716;
if (a0_t7717) {
a0_s2419 a0_t7721 = a0_v7709;
int32_t a0_t7720 = a0_t7721.payload.v1.a0_m7347;
a0_s2419 a0_t7712;__builtin_memset(&a0_t7712,0,sizeof(a0_t7712));
a0_t7712.tag=1U;
a0_t7712.payload.v1.a0_m7347=a0_t7720;
return a0_t7712;
}
a0_s2419 a0_t7723 = a0_v7709;
a0_s2168* a0_t7722 = a0_t7723.payload.v0.a0_m7345;
a0_t2787 = a0_t7722;goto a0_yield2787;
}
a0_yield2787:;
a0_s2168* a0_v2788 = a0_t2787;
a0_s2168* a0_t2791 = a0_v2788;
void *a0_p2792 = (uint8_t*)a0_t2791 + 0ULL;
a0_s2151* a0_t2792;
__builtin_memcpy(&a0_t2792,a0_p2792,sizeof(a0_t2792));
a0_s2146* a0_t2793 = a0_v2769;
a0_s2146* a0_t2794 = a0_v2769;
void *a0_p2795 = (uint8_t*)a0_t2794 + 8ULL;
a0_s2149 a0_t2795;
__builtin_memcpy(&a0_t2795,a0_p2795,sizeof(a0_t2795));
uint64_t a0_t2796 = a0_t2795.a0_m7320;
double a0_t2797 = (double)(0.0);
a0_f3788(a0_t2792,a0_t2793,a0_t2796,a0_t2797);
a0_unit a0_t2790 = {};
a0_s2168* a0_t2801 = a0_v2788;
a0_s2419 a0_t2800;__builtin_memset(&a0_t2800,0,sizeof(a0_t2800));
a0_t2800.tag=0U;
a0_t2800.payload.v0.a0_m7345=a0_t2801;
return a0_t2800;
}
static a0_s2805 a0_f2803(uint32_t a0_v2804) {
uint32_t a0_t2807 = a0_v2804;
uint32_t a0_t2808 = (uint32_t)(0ULL);
bool a0_t2809 = a0_t2807==a0_t2808;
bool a0_t2813 = a0_t2809;
if (!a0_t2813) {
uint32_t a0_t2810 = a0_v2804;
uint32_t a0_t2811 = (uint32_t)(62ULL);
bool a0_t2812 = a0_t2810>a0_t2811;
a0_t2813 = a0_t2812;
}
if (a0_t2813) {
int32_t a0_t2817 = a0_c2123;
a0_s2805 a0_t2816;__builtin_memset(&a0_t2816,0,sizeof(a0_t2816));
a0_t2816.tag=1U;
a0_t2816.payload.v1.a0_m7355=a0_t2817;
return a0_t2816;
}
uint64_t a0_t2822 = (uint64_t)sizeof(a0_s2146);
uint64_t a0_t2823 = (uint64_t)a0_t2822;
void* a0_t2821 = a0_f1136(a0_t2823);
a0_s2146* a0_t2824 = (a0_s2146*)a0_t2821;
a0_s2146* a0_v2825 = a0_t2824;
a0_s2146* a0_t2826 = a0_v2825;
uint64_t a0_t2827 = (uint64_t)(0ULL);
a0_s2146* a0_t2828 = (a0_s2146*)(uintptr_t)a0_t2827;
bool a0_t2829 = a0_t2826==a0_t2828;
if (a0_t2829) {
int32_t a0_t2833 = a0_c2125;
a0_s2805 a0_t2832;__builtin_memset(&a0_t2832,0,sizeof(a0_t2832));
a0_t2832.tag=1U;
a0_t2832.payload.v1.a0_m7355=a0_t2833;
return a0_t2832;
}
a0_s2146* a0_t2836 = a0_v2825;
void *a0_p2837 = (uint8_t*)a0_t2836 + 0ULL;
uint32_t a0_t2838 = a0_v2804;
__builtin_memcpy(a0_p2837,&a0_t2838,sizeof(a0_t2838));
a0_s2146* a0_t2840 = a0_v2825;
void *a0_p2841 = (uint8_t*)a0_t2840 + 8ULL;
a0_s2149 a0_t2843 = a0_f7724();
__builtin_memcpy(a0_p2841,&a0_t2843,sizeof(a0_t2843));
a0_s2146* a0_t2847 = a0_v2825;
a0_s2805 a0_t2846;__builtin_memset(&a0_t2846,0,sizeof(a0_t2846));
a0_t2846.tag=0U;
a0_t2846.payload.v0.a0_m7353=a0_t2847;
return a0_t2846;
}
static void a0_f2849(a0_s2146* a0_v2850) {
a0_s2146* a0_t2852 = a0_v2850;
uint64_t a0_t2853 = (uint64_t)(0ULL);
a0_s2146* a0_t2854 = (a0_s2146*)(uintptr_t)a0_t2853;
bool a0_t2855 = a0_t2852!=a0_t2854;
if (a0_t2855) {
a0_s2146* a0_t2859 = a0_v2850;
void *a0_p2860 = (uint8_t*)a0_t2859 + 8ULL;
a0_s2149* a0_t2861 = a0_p2860;
a0_s2149* a0_t2863 = (a0_s2149*)a0_t2861;
a0_f7736(a0_t2863);
a0_unit a0_t2858 = {};
a0_s2146* a0_t2867 = a0_v2850;
void* a0_t2868 = (void*)a0_t2867;
free(a0_t2868);
a0_unit a0_t2866 = {};
}
}
static bool a0_f2871(int32_t a0_v2872) {
int32_t a0_t2874 = a0_v2872;
int32_t a0_t2875 = a0_c2111;
bool a0_t2876 = a0_t2874>=a0_t2875;
bool a0_t2880 = a0_t2876;
if (a0_t2880) {
int32_t a0_t2877 = a0_v2872;
int32_t a0_t2878 = a0_c2115;
bool a0_t2879 = a0_t2877<=a0_t2878;
a0_t2880 = a0_t2879;
}
return a0_t2880;
}
static bool a0_f2882(double a0_v2883) {
double a0_t2885 = a0_v2883;
double a0_t2886 = (double)(1.7976931348623157e308);
bool a0_t2887 = a0_t2885<=a0_t2886;
bool a0_t2892 = a0_t2887;
if (a0_t2892) {
double a0_t2888 = a0_v2883;
double a0_t2889 = (double)(1.7976931348623157e308);
double a0_t2890 = -a0_t2889;
bool a0_t2891 = a0_t2888>=a0_t2890;
a0_t2892 = a0_t2891;
}
return a0_t2892;
}
static bool a0_f2894(uint32_t a0_v2895,a0_s2140 a0_v2896) {
uint32_t a0_t2898 = a0_v2895;
uint32_t a0_t2899 = (uint32_t)(0ULL);
bool a0_t2900 = a0_t2898==a0_t2899;
bool a0_t2904 = a0_t2900;
if (!a0_t2904) {
uint32_t a0_t2901 = a0_v2895;
uint32_t a0_t2902 = (uint32_t)(62ULL);
bool a0_t2903 = a0_t2901>a0_t2902;
a0_t2904 = a0_t2903;
}
bool a0_t2909 = a0_t2904;
if (!a0_t2909) {
a0_s2140 a0_t2905 = a0_v2896;
int32_t a0_t2906 = a0_t2905.a0_m2142;
int32_t a0_t2907 = a0_c2103;
bool a0_t2908 = a0_t2906<a0_t2907;
a0_t2909 = a0_t2908;
}
bool a0_t2914 = a0_t2909;
if (!a0_t2914) {
a0_s2140 a0_t2910 = a0_v2896;
int32_t a0_t2911 = a0_t2910.a0_m2142;
int32_t a0_t2912 = a0_c2121;
bool a0_t2913 = a0_t2911>a0_t2912;
a0_t2914 = a0_t2913;
}
bool a0_t2919 = a0_t2914;
if (!a0_t2919) {
a0_s2140 a0_t2915 = a0_v2896;
uint32_t a0_t2916 = a0_t2915.a0_m2143;
uint32_t a0_t2917 = a0_v2895;
bool a0_t2918 = a0_t2916>=a0_t2917;
a0_t2919 = a0_t2918;
}
if (a0_t2919) {
bool a0_t2921 = false;
return a0_t2921;
}
a0_s2140 a0_t2926 = a0_v2896;
double a0_t2927 = a0_t2926.a0_m2145;
bool a0_t2925 = a0_f2882(a0_t2927);
bool a0_t2928 = !a0_t2925;
if (a0_t2928) {
bool a0_t2930 = false;
return a0_t2930;
}
a0_s2140 a0_t2933 = a0_v2896;
int32_t a0_t2934 = a0_t2933.a0_m2142;
int32_t a0_t2935 = a0_c2117;
bool a0_t2936 = a0_t2934>=a0_t2935;
if (a0_t2936) {
a0_s2140 a0_t2938 = a0_v2896;
uint32_t a0_t2939 = a0_t2938.a0_m2144;
uint32_t a0_t2940 = a0_v2895;
bool a0_t2941 = a0_t2939<a0_t2940;
bool a0_t2947 = a0_t2941;
if (a0_t2947) {
a0_s2140 a0_t2942 = a0_v2896;
uint32_t a0_t2943 = a0_t2942.a0_m2144;
a0_s2140 a0_t2944 = a0_v2896;
uint32_t a0_t2945 = a0_t2944.a0_m2143;
bool a0_t2946 = a0_t2943!=a0_t2945;
a0_t2947 = a0_t2946;
}
return a0_t2947;
}
bool a0_t2950 = true;
return a0_t2950;
}
static bool a0_f2952(a0_s2146* a0_v2953) {
int64_t a0_t2955 = (int64_t)(1ULL);
int64_t a0_t2956 = (int64_t)(0ULL-(uint64_t)a0_t2955);
int64_t a0_t2957 = (int64_t)a0_t2956;
uint64_t a0_t2958 = (uint64_t)a0_t2957;
uint64_t a0_t2959 = (uint64_t)(1ULL);
uint64_t a0_t2960 = a0_t2958 >> ((uint64_t)a0_t2959 & 63);
uint64_t a0_t2961 = (uint64_t)a0_t2960;
uint64_t a0_v2962 = a0_t2961;
a0_s2146* a0_t2963 = a0_v2953;
uint64_t a0_t2964 = (uint64_t)(0ULL);
a0_s2146* a0_t2965 = (a0_s2146*)(uintptr_t)a0_t2964;
bool a0_t2966 = a0_t2963!=a0_t2965;
bool a0_t2971 = a0_t2966;
if (a0_t2971) {
a0_s2146* a0_t2967 = a0_v2953;
void *a0_p2968 = (uint8_t*)a0_t2967 + 0ULL;
uint32_t a0_t2968;
__builtin_memcpy(&a0_t2968,a0_p2968,sizeof(a0_t2968));
uint32_t a0_t2969 = (uint32_t)(0ULL);
bool a0_t2970 = a0_t2968!=a0_t2969;
a0_t2971 = a0_t2970;
}
bool a0_t2976 = a0_t2971;
if (a0_t2976) {
a0_s2146* a0_t2972 = a0_v2953;
void *a0_p2973 = (uint8_t*)a0_t2972 + 0ULL;
uint32_t a0_t2973;
__builtin_memcpy(&a0_t2973,a0_p2973,sizeof(a0_t2973));
uint32_t a0_t2974 = (uint32_t)(62ULL);
bool a0_t2975 = a0_t2973<=a0_t2974;
a0_t2976 = a0_t2975;
}
bool a0_t2984 = a0_t2976;
if (a0_t2984) {
a0_s2146* a0_t2977 = a0_v2953;
void *a0_p2978 = (uint8_t*)a0_t2977 + 8ULL;
a0_s2149 a0_t2978;
__builtin_memcpy(&a0_t2978,a0_p2978,sizeof(a0_t2978));
uint64_t a0_t2979 = a0_t2978.a0_m7320;
a0_s2146* a0_t2980 = a0_v2953;
void *a0_p2981 = (uint8_t*)a0_t2980 + 8ULL;
a0_s2149 a0_t2981;
__builtin_memcpy(&a0_t2981,a0_p2981,sizeof(a0_t2981));
uint64_t a0_t2982 = a0_t2981.a0_m7321;
bool a0_t2983 = a0_t2979<=a0_t2982;
a0_t2984 = a0_t2983;
}
bool a0_t2993 = a0_t2984;
if (a0_t2993) {
a0_s2146* a0_t2985 = a0_v2953;
void *a0_p2986 = (uint8_t*)a0_t2985 + 8ULL;
a0_s2149 a0_t2986;
__builtin_memcpy(&a0_t2986,a0_p2986,sizeof(a0_t2986));
uint64_t a0_t2987 = a0_t2986.a0_m7321;
uint64_t a0_t2988 = a0_v2962;
uint64_t a0_t2989 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t2990 = (uint64_t)a0_t2989;
uint64_t a0_t2991 = (uint64_t)a0_udiv(a0_t2988,a0_t2990,64,0);
bool a0_t2992 = a0_t2987<=a0_t2991;
a0_t2993 = a0_t2992;
}
bool a0_t3007 = a0_t2993;
if (a0_t3007) {
a0_s2146* a0_t2994 = a0_v2953;
void *a0_p2995 = (uint8_t*)a0_t2994 + 8ULL;
a0_s2149 a0_t2995;
__builtin_memcpy(&a0_t2995,a0_p2995,sizeof(a0_t2995));
uint64_t a0_t2996 = a0_t2995.a0_m7321;
uint64_t a0_t2997 = (uint64_t)(0ULL);
bool a0_t2998 = a0_t2996==a0_t2997;
bool a0_t3006 = a0_t2998;
if (!a0_t3006) {
a0_s2146* a0_t2999 = a0_v2953;
void *a0_p3000 = (uint8_t*)a0_t2999 + 8ULL;
a0_s2149 a0_t3000;
__builtin_memcpy(&a0_t3000,a0_p3000,sizeof(a0_t3000));
a0_s2140* a0_t3001 = a0_t3000.a0_m7319;
uint64_t a0_t3002 = (uint64_t)(0ULL);
a0_s2140* a0_t3004 = (a0_s2140*)(uintptr_t)a0_t3002;
bool a0_t3005 = a0_t3001!=a0_t3004;
a0_t3006 = a0_t3005;
}
a0_t3007 = a0_t3006;
}
return a0_t3007;
}
static int32_t a0_f3009(a0_s2146* a0_v3010,int32_t a0_v3011,uint32_t a0_v3012,uint32_t a0_v3013,double a0_v3014) {
a0_s2146* a0_t3018 = a0_v3010;
bool a0_t3017 = a0_f2952(a0_t3018);
bool a0_t3019 = !a0_t3017;
if (a0_t3019) {
int32_t a0_t3021 = a0_c2123;
return a0_t3021;
}
int32_t a0_t3026 = a0_v3011;
uint32_t a0_t3028 = a0_v3012;
uint32_t a0_t3030 = a0_v3013;
double a0_t3032 = a0_v3014;
a0_s2140 a0_t3024;
a0_t3024.a0_m2142 = a0_t3026;
a0_t3024.a0_m2143 = a0_t3028;
a0_t3024.a0_m2144 = a0_t3030;
a0_t3024.a0_m2145 = a0_t3032;
a0_s2140 a0_v3033 = a0_t3024;
a0_s2146* a0_t3036 = a0_v3010;
void *a0_p3037 = (uint8_t*)a0_t3036 + 0ULL;
uint32_t a0_t3037;
__builtin_memcpy(&a0_t3037,a0_p3037,sizeof(a0_t3037));
a0_s2140 a0_t3038 = a0_v3033;
bool a0_t3035 = a0_f2894(a0_t3037,a0_t3038);
bool a0_t3039 = !a0_t3035;
if (a0_t3039) {
int32_t a0_t3041 = a0_c2123;
return a0_t3041;
}
a0_s2146* a0_t3046 = a0_v3010;
void *a0_p3047 = (uint8_t*)a0_t3046 + 8ULL;
a0_s2149* a0_t3048 = a0_p3047;
a0_s2149* a0_t3049 = (a0_s2149*)a0_t3048;
a0_s2140 a0_t3050 = a0_v3033;
bool a0_t3045 = a0_f7757(a0_t3049,a0_t3050);
bool a0_t3051 = !a0_t3045;
if (a0_t3051) {
int32_t a0_t3053 = a0_c2125;
return a0_t3053;
}
int32_t a0_t3056 = (int32_t)(0ULL);
return a0_t3056;
}
static int32_t a0_f3058(a0_s2146* a0_v3059,uint64_t a0_v3060,double a0_v3061) {
a0_s2146* a0_t3065 = a0_v3059;
bool a0_t3064 = a0_f2952(a0_t3065);
bool a0_t3066 = !a0_t3064;
bool a0_t3072 = a0_t3066;
if (!a0_t3072) {
uint64_t a0_t3067 = a0_v3060;
a0_s2146* a0_t3068 = a0_v3059;
void *a0_p3069 = (uint8_t*)a0_t3068 + 8ULL;
a0_s2149 a0_t3069;
__builtin_memcpy(&a0_t3069,a0_p3069,sizeof(a0_t3069));
uint64_t a0_t3070 = a0_t3069.a0_m7320;
bool a0_t3071 = a0_t3067>=a0_t3070;
a0_t3072 = a0_t3071;
}
if (a0_t3072) {
int32_t a0_t3074 = a0_c2123;
return a0_t3074;
}
a0_s2146* a0_t3077 = a0_v3059;
void *a0_p3078 = (uint8_t*)a0_t3077 + 8ULL;
a0_s2149 a0_t3078;
__builtin_memcpy(&a0_t3078,a0_p3078,sizeof(a0_t3078));
a0_s2140* a0_t3079 = a0_t3078.a0_m7319;
uint64_t a0_t3080 = a0_v3060;
void *a0_p3081 = (uint8_t*)a0_t3079 + (intptr_t)a0_t3080 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t3081;
__builtin_memcpy(&a0_t3081,a0_p3081,sizeof(a0_t3081));
a0_s2140 a0_v3082 = a0_t3081;
a0_s2140 a0_t3085 = a0_v3082;
int32_t a0_t3086 = a0_t3085.a0_m2142;
bool a0_t3084 = a0_f2871(a0_t3086);
bool a0_t3087 = !a0_t3084;
if (a0_t3087) {
int32_t a0_t3089 = a0_c2123;
return a0_t3089;
}
void *a0_p3092 = (void*)&a0_v3082;
void *a0_p3093 = (uint8_t*)a0_p3092 + 16ULL;
double a0_t3094 = a0_v3061;
__builtin_memcpy(a0_p3093,&a0_t3094,sizeof(a0_t3094));
a0_s2146* a0_t3098 = a0_v3059;
void *a0_p3099 = (uint8_t*)a0_t3098 + 0ULL;
uint32_t a0_t3099;
__builtin_memcpy(&a0_t3099,a0_p3099,sizeof(a0_t3099));
a0_s2140 a0_t3100 = a0_v3082;
bool a0_t3097 = a0_f2894(a0_t3099,a0_t3100);
bool a0_t3101 = !a0_t3097;
if (a0_t3101) {
int32_t a0_t3103 = a0_c2123;
return a0_t3103;
}
a0_s2146* a0_t3106 = a0_v3059;
void *a0_p3107 = (uint8_t*)a0_t3106 + 8ULL;
a0_s2149 a0_t3107;
__builtin_memcpy(&a0_t3107,a0_p3107,sizeof(a0_t3107));
a0_s2140* a0_t3108 = a0_t3107.a0_m7319;
uint64_t a0_t3109 = a0_v3060;
void *a0_p3110 = (uint8_t*)a0_t3108 + (intptr_t)a0_t3109 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t3111 = a0_v3082;
__builtin_memcpy(a0_p3110,&a0_t3111,sizeof(a0_t3111));
int32_t a0_t3113 = (int32_t)(0ULL);
return a0_t3113;
}
static bool a0_f3115(a0_s2146* a0_v3116) {
a0_s2146* a0_t3120 = a0_v3116;
bool a0_t3119 = a0_f2952(a0_t3120);
bool a0_t3121 = !a0_t3119;
if (a0_t3121) {
bool a0_t3123 = false;
return a0_t3123;
}
uint64_t a0_t3126 = (uint64_t)(0ULL);
uint64_t a0_v3127 = a0_t3126;
while (true) {
uint64_t a0_t3128 = a0_v3127;
a0_s2146* a0_t3129 = a0_v3116;
void *a0_p3130 = (uint8_t*)a0_t3129 + 8ULL;
a0_s2149 a0_t3130;
__builtin_memcpy(&a0_t3130,a0_p3130,sizeof(a0_t3130));
uint64_t a0_t3131 = a0_t3130.a0_m7320;
bool a0_t3132 = a0_t3128<a0_t3131;
if (!a0_t3132) break;
{
a0_s2146* a0_t3136 = a0_v3116;
void *a0_p3137 = (uint8_t*)a0_t3136 + 0ULL;
uint32_t a0_t3137;
__builtin_memcpy(&a0_t3137,a0_p3137,sizeof(a0_t3137));
a0_s2146* a0_t3138 = a0_v3116;
void *a0_p3139 = (uint8_t*)a0_t3138 + 8ULL;
a0_s2149 a0_t3139;
__builtin_memcpy(&a0_t3139,a0_p3139,sizeof(a0_t3139));
a0_s2140* a0_t3140 = a0_t3139.a0_m7319;
uint64_t a0_t3141 = a0_v3127;
void *a0_p3142 = (uint8_t*)a0_t3140 + (intptr_t)a0_t3141 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t3142;
__builtin_memcpy(&a0_t3142,a0_p3142,sizeof(a0_t3142));
bool a0_t3135 = a0_f2894(a0_t3137,a0_t3142);
bool a0_t3143 = !a0_t3135;
if (a0_t3143) {
bool a0_t3145 = false;
return a0_t3145;
}
void *a0_p3148 = (void*)&a0_v3127;
uint64_t a0_t3149 = a0_v3127;
uint64_t a0_t3150 = (uint64_t)(1ULL);
uint64_t a0_t3151 = (uint64_t)((uint64_t)a0_t3149+(uint64_t)a0_t3150);
__builtin_memcpy(a0_p3148,&a0_t3151,sizeof(a0_t3151));
}
}
bool a0_t3154 = true;
return a0_t3154;
}
static void a0_f3156(a0_s2151* a0_v3157) {
a0_s2151* a0_t3159 = a0_v3157;
uint64_t a0_t3160 = (uint64_t)(0ULL);
a0_s2151* a0_t3161 = (a0_s2151*)(uintptr_t)a0_t3160;
bool a0_t3162 = a0_t3159!=a0_t3161;
if (a0_t3162) {
a0_s2151* a0_t3166 = a0_v3157;
void *a0_p3167 = (uint8_t*)a0_t3166 + 16ULL;
a0_s685* a0_t3167;
__builtin_memcpy(&a0_t3167,a0_p3167,sizeof(a0_t3167));
void* a0_t3168 = (void*)a0_t3167;
free(a0_t3168);
a0_unit a0_t3165 = {};
a0_s2151* a0_t3172 = a0_v3157;
void* a0_t3173 = (void*)a0_t3172;
free(a0_t3173);
a0_unit a0_t3171 = {};
}
}
static a0_s3179 a0_f3176(uint32_t a0_v3177,uint32_t a0_v3178) {
uint32_t a0_t3181 = a0_v3177;
uint32_t a0_t3182 = (uint32_t)(0ULL);
bool a0_t3183 = a0_t3181==a0_t3182;
bool a0_t3187 = a0_t3183;
if (!a0_t3187) {
uint32_t a0_t3184 = a0_v3177;
uint32_t a0_t3185 = (uint32_t)(62ULL);
bool a0_t3186 = a0_t3184>a0_t3185;
a0_t3187 = a0_t3186;
}
if (a0_t3187) {
int32_t a0_t3191 = a0_c2123;
a0_s3179 a0_t3190;__builtin_memset(&a0_t3190,0,sizeof(a0_t3190));
a0_t3190.tag=1U;
a0_t3190.payload.v1.a0_m7359=a0_t3191;
return a0_t3190;
}
uint32_t a0_t3194 = a0_v3177;
uint32_t a0_t3195 = a0_v3178;
bool a0_t3196 = a0_t3194>a0_t3195;
bool a0_t3200 = a0_t3196;
if (!a0_t3200) {
uint32_t a0_t3197 = a0_v3177;
uint32_t a0_t3198 = (uint32_t)(24ULL);
bool a0_t3199 = a0_t3197>a0_t3198;
a0_t3200 = a0_t3199;
}
if (a0_t3200) {
int32_t a0_t3204 = a0_c2127;
a0_s3179 a0_t3203;__builtin_memset(&a0_t3203,0,sizeof(a0_t3203));
a0_t3203.tag=1U;
a0_t3203.payload.v1.a0_m7359=a0_t3204;
return a0_t3203;
}
uint32_t a0_t3209 = a0_v3177;
a0_s3179 a0_t3208 = a0_f3211(a0_t3209);
return a0_t3208;
}
static a0_s3179 a0_f3211(uint32_t a0_v3212) {
uint64_t a0_t3217;
{
uint32_t a0_t3216 = a0_v3212;
a0_s2177 a0_t3215 = a0_f2175(a0_t3216);
a0_s2177 a0_v7845 = a0_t3215;
a0_s2177 a0_t7854 = a0_v7845;
uint32_t a0_t7851 = a0_t7854.tag;
uint32_t a0_t7852 = (uint32_t)(1ULL);
bool a0_t7853 = a0_t7851==a0_t7852;
if (a0_t7853) {
a0_s2177 a0_t7857 = a0_v7845;
int32_t a0_t7856 = a0_t7857.payload.v1.a0_m7339;
a0_s3179 a0_t7848;__builtin_memset(&a0_t7848,0,sizeof(a0_t7848));
a0_t7848.tag=1U;
a0_t7848.payload.v1.a0_m7359=a0_t7856;
return a0_t7848;
}
a0_s2177 a0_t7859 = a0_v7845;
uint64_t a0_t7858 = a0_t7859.payload.v0.a0_m7337;
a0_t3217 = a0_t7858;goto a0_yield3217;
}
a0_yield3217:;
uint64_t a0_v3218 = a0_t3217;
uint64_t a0_t3219 = a0_v3218;
int64_t a0_t3220 = (int64_t)(1ULL);
int64_t a0_t3221 = (int64_t)(0ULL-(uint64_t)a0_t3220);
int64_t a0_t3222 = (int64_t)a0_t3221;
uint64_t a0_t3223 = (uint64_t)a0_t3222;
uint64_t a0_t3224 = (uint64_t)(1ULL);
uint64_t a0_t3225 = a0_t3223 >> ((uint64_t)a0_t3224 & 63);
uint64_t a0_t3226 = (uint64_t)a0_t3225;
bool a0_t3227 = a0_t3219>a0_t3226;
if (a0_t3227) {
int32_t a0_t3231 = a0_c2127;
a0_s3179 a0_t3230;__builtin_memset(&a0_t3230,0,sizeof(a0_t3230));
a0_t3230.tag=1U;
a0_t3230.payload.v1.a0_m7359=a0_t3231;
return a0_t3230;
}
uint64_t a0_t3234 = (uint64_t)(1ULL);
uint64_t a0_t3235 = (uint64_t)a0_t3234;
uint32_t a0_t3236 = a0_v3212;
uint64_t a0_t3237 = (uint64_t)a0_t3236;
uint64_t a0_t3238 = (uint64_t)((uint64_t)a0_t3235<<((uint64_t)a0_t3237 & 63));
uint64_t a0_v3239 = a0_t3238;
uint64_t a0_t3242 = (uint64_t)sizeof(a0_s2151);
uint64_t a0_t3243 = (uint64_t)a0_t3242;
void* a0_t3241 = a0_f1136(a0_t3243);
a0_s2151* a0_t3244 = (a0_s2151*)a0_t3241;
a0_s2151* a0_v3245 = a0_t3244;
a0_s2151* a0_t3246 = a0_v3245;
uint64_t a0_t3247 = (uint64_t)(0ULL);
a0_s2151* a0_t3248 = (a0_s2151*)(uintptr_t)a0_t3247;
bool a0_t3249 = a0_t3246==a0_t3248;
if (a0_t3249) {
int32_t a0_t3253 = a0_c2125;
a0_s3179 a0_t3252;__builtin_memset(&a0_t3252,0,sizeof(a0_t3252));
a0_t3252.tag=1U;
a0_t3252.payload.v1.a0_m7359=a0_t3253;
return a0_t3252;
}
uint64_t a0_t3258 = a0_v3218;
void* a0_t3257 = a0_f1136(a0_t3258);
a0_s685* a0_t3259 = (a0_s685*)a0_t3257;
a0_s685* a0_v3260 = a0_t3259;
a0_s685* a0_t3261 = a0_v3260;
uint64_t a0_t3262 = (uint64_t)(0ULL);
a0_s685* a0_t3263 = (a0_s685*)(uintptr_t)a0_t3262;
bool a0_t3264 = a0_t3261==a0_t3263;
if (a0_t3264) {
a0_s2151* a0_t3268 = a0_v3245;
void* a0_t3269 = (void*)a0_t3268;
free(a0_t3269);
a0_unit a0_t3267 = {};
int32_t a0_t3273 = a0_c2125;
a0_s3179 a0_t3272;__builtin_memset(&a0_t3272,0,sizeof(a0_t3272));
a0_t3272.tag=1U;
a0_t3272.payload.v1.a0_m7359=a0_t3273;
return a0_t3272;
}
a0_s2151* a0_t3276 = a0_v3245;
void *a0_p3277 = (uint8_t*)a0_t3276 + 0ULL;
uint32_t a0_t3278 = a0_v3212;
__builtin_memcpy(a0_p3277,&a0_t3278,sizeof(a0_t3278));
a0_s2151* a0_t3280 = a0_v3245;
void *a0_p3281 = (uint8_t*)a0_t3280 + 8ULL;
uint64_t a0_t3282 = a0_v3239;
__builtin_memcpy(a0_p3281,&a0_t3282,sizeof(a0_t3282));
a0_s2151* a0_t3284 = a0_v3245;
void *a0_p3285 = (uint8_t*)a0_t3284 + 16ULL;
a0_s685* a0_t3286 = a0_v3260;
__builtin_memcpy(a0_p3285,&a0_t3286,sizeof(a0_t3286));
uint64_t a0_t3288 = (uint64_t)(0ULL);
uint64_t a0_v3289 = a0_t3288;
while (true) {
uint64_t a0_t3290 = a0_v3289;
uint64_t a0_t3291 = a0_v3239;
bool a0_t3292 = a0_t3290<a0_t3291;
if (!a0_t3292) break;
{
a0_s685* a0_t3294 = a0_v3260;
uint64_t a0_t3295 = a0_v3289;
void *a0_p3296 = (uint8_t*)a0_t3294 + (intptr_t)a0_t3295 * (intptr_t)sizeof(a0_s685);
double a0_t3299 = (double)(0.0);
double a0_t3301 = (double)(0.0);
a0_s685 a0_t3297;
a0_t3297.a0_m688 = a0_t3299;
a0_t3297.a0_m689 = a0_t3301;
__builtin_memcpy(a0_p3296,&a0_t3297,sizeof(a0_t3297));
void *a0_p3303 = (void*)&a0_v3289;
uint64_t a0_t3304 = a0_v3289;
uint64_t a0_t3305 = (uint64_t)(1ULL);
uint64_t a0_t3306 = (uint64_t)((uint64_t)a0_t3304+(uint64_t)a0_t3305);
__builtin_memcpy(a0_p3303,&a0_t3306,sizeof(a0_t3306));
}
}
a0_s685* a0_t3309 = a0_v3260;
int64_t a0_t3310 = (int64_t)(0ULL);
void *a0_p3311 = (uint8_t*)a0_t3309 + (intptr_t)a0_t3310 * (intptr_t)sizeof(a0_s685);
void *a0_p3312 = (uint8_t*)a0_p3311 + 0ULL;
double a0_t3313 = (double)(1.0);
__builtin_memcpy(a0_p3312,&a0_t3313,sizeof(a0_t3313));
a0_s2151* a0_t3317 = a0_v3245;
a0_s3179 a0_t3316;__builtin_memset(&a0_t3316,0,sizeof(a0_t3316));
a0_t3316.tag=0U;
a0_t3316.payload.v0.a0_m7357=a0_t3317;
return a0_t3316;
}
static a0_a7361 a0_f3319(a0_s2140 a0_v3320) {
double a0_t3326 = (double)(1.0);
double a0_t3327 = (double)(0.0);
a0_s685 a0_t3325 = a0_f690(a0_t3326,a0_t3327);
a0_s685 a0_v3328 = a0_t3325;
double a0_t3331 = (double)(0.0);
double a0_t3332 = (double)(0.0);
a0_s685 a0_t3330 = a0_f690(a0_t3331,a0_t3332);
a0_s685 a0_v3333 = a0_t3330;
double a0_t3336 = (double)(0.0);
double a0_t3337 = (double)(0.0);
a0_s685 a0_t3335 = a0_f690(a0_t3336,a0_t3337);
a0_s685 a0_v3338 = a0_t3335;
double a0_t3341 = (double)(1.0);
double a0_t3342 = (double)(0.0);
a0_s685 a0_t3340 = a0_f690(a0_t3341,a0_t3342);
a0_s685 a0_v3343 = a0_t3340;
a0_s2140 a0_t3344 = a0_v3320;
int32_t a0_t3345 = a0_t3344.a0_m2142;
int32_t a0_t3346 = a0_c2103;
bool a0_t3347 = a0_t3345==a0_t3346;
if (a0_t3347) {
double a0_t3349 = (double)(0.7071067811865475244);
double a0_v3350 = a0_t3349;
void *a0_p3351 = (void*)&a0_v3328;
double a0_t3354 = a0_v3350;
double a0_t3355 = (double)(0.0);
a0_s685 a0_t3353 = a0_f690(a0_t3354,a0_t3355);
__builtin_memcpy(a0_p3351,&a0_t3353,sizeof(a0_t3353));
void *a0_p3357 = (void*)&a0_v3333;
a0_s685 a0_t3358 = a0_v3328;
__builtin_memcpy(a0_p3357,&a0_t3358,sizeof(a0_t3358));
void *a0_p3360 = (void*)&a0_v3338;
a0_s685 a0_t3361 = a0_v3328;
__builtin_memcpy(a0_p3360,&a0_t3361,sizeof(a0_t3361));
void *a0_p3363 = (void*)&a0_v3343;
double a0_t3366 = a0_v3350;
double a0_t3367 = -a0_t3366;
double a0_t3368 = (double)(0.0);
a0_s685 a0_t3365 = a0_f690(a0_t3367,a0_t3368);
__builtin_memcpy(a0_p3363,&a0_t3365,sizeof(a0_t3365));
}
else {
a0_s2140 a0_t3371 = a0_v3320;
int32_t a0_t3372 = a0_t3371.a0_m2142;
int32_t a0_t3373 = a0_c2105;
bool a0_t3374 = a0_t3372==a0_t3373;
bool a0_t3379 = a0_t3374;
if (!a0_t3379) {
a0_s2140 a0_t3375 = a0_v3320;
int32_t a0_t3376 = a0_t3375.a0_m2142;
int32_t a0_t3377 = a0_c2117;
bool a0_t3378 = a0_t3376==a0_t3377;
a0_t3379 = a0_t3378;
}
bool a0_t3384 = a0_t3379;
if (!a0_t3384) {
a0_s2140 a0_t3380 = a0_v3320;
int32_t a0_t3381 = a0_t3380.a0_m2142;
int32_t a0_t3382 = a0_c2121;
bool a0_t3383 = a0_t3381==a0_t3382;
a0_t3384 = a0_t3383;
}
if (a0_t3384) {
void *a0_p3386 = (void*)&a0_v3328;
double a0_t3389 = (double)(0.0);
double a0_t3390 = (double)(0.0);
a0_s685 a0_t3388 = a0_f690(a0_t3389,a0_t3390);
__builtin_memcpy(a0_p3386,&a0_t3388,sizeof(a0_t3388));
void *a0_p3392 = (void*)&a0_v3343;
a0_s685 a0_t3393 = a0_v3328;
__builtin_memcpy(a0_p3392,&a0_t3393,sizeof(a0_t3393));
void *a0_p3395 = (void*)&a0_v3333;
double a0_t3398 = (double)(1.0);
double a0_t3399 = (double)(0.0);
a0_s685 a0_t3397 = a0_f690(a0_t3398,a0_t3399);
__builtin_memcpy(a0_p3395,&a0_t3397,sizeof(a0_t3397));
void *a0_p3401 = (void*)&a0_v3338;
a0_s685 a0_t3402 = a0_v3333;
__builtin_memcpy(a0_p3401,&a0_t3402,sizeof(a0_t3402));
}
else {
a0_s2140 a0_t3405 = a0_v3320;
int32_t a0_t3406 = a0_t3405.a0_m2142;
int32_t a0_t3407 = a0_c2107;
bool a0_t3408 = a0_t3406==a0_t3407;
if (a0_t3408) {
void *a0_p3410 = (void*)&a0_v3328;
double a0_t3413 = (double)(0.0);
double a0_t3414 = (double)(0.0);
a0_s685 a0_t3412 = a0_f690(a0_t3413,a0_t3414);
__builtin_memcpy(a0_p3410,&a0_t3412,sizeof(a0_t3412));
void *a0_p3416 = (void*)&a0_v3343;
a0_s685 a0_t3417 = a0_v3328;
__builtin_memcpy(a0_p3416,&a0_t3417,sizeof(a0_t3417));
void *a0_p3419 = (void*)&a0_v3333;
double a0_t3422 = (double)(0.0);
double a0_t3423 = (double)(1.0);
double a0_t3424 = -a0_t3423;
a0_s685 a0_t3421 = a0_f690(a0_t3422,a0_t3424);
__builtin_memcpy(a0_p3419,&a0_t3421,sizeof(a0_t3421));
void *a0_p3426 = (void*)&a0_v3338;
double a0_t3429 = (double)(0.0);
double a0_t3430 = (double)(1.0);
a0_s685 a0_t3428 = a0_f690(a0_t3429,a0_t3430);
__builtin_memcpy(a0_p3426,&a0_t3428,sizeof(a0_t3428));
}
else {
a0_s2140 a0_t3433 = a0_v3320;
int32_t a0_t3434 = a0_t3433.a0_m2142;
int32_t a0_t3435 = a0_c2109;
bool a0_t3436 = a0_t3434==a0_t3435;
bool a0_t3441 = a0_t3436;
if (!a0_t3441) {
a0_s2140 a0_t3437 = a0_v3320;
int32_t a0_t3438 = a0_t3437.a0_m2142;
int32_t a0_t3439 = a0_c2119;
bool a0_t3440 = a0_t3438==a0_t3439;
a0_t3441 = a0_t3440;
}
if (a0_t3441) {
void *a0_p3443 = (void*)&a0_v3343;
double a0_t3446 = (double)(1.0);
double a0_t3447 = -a0_t3446;
double a0_t3448 = (double)(0.0);
a0_s685 a0_t3445 = a0_f690(a0_t3447,a0_t3448);
__builtin_memcpy(a0_p3443,&a0_t3445,sizeof(a0_t3445));
}
else {
{
a0_s2140 a0_t3454 = a0_v3320;
double a0_t3455 = a0_t3454.a0_m2145;
double a0_t3456 = (double)(2.0);
double a0_t3457 = a0_t3455/a0_t3456;
double a0_t3453 = cos(a0_t3457);
double a0_v3458 = a0_t3453;
a0_s2140 a0_t3461 = a0_v3320;
double a0_t3462 = a0_t3461.a0_m2145;
double a0_t3463 = (double)(2.0);
double a0_t3464 = a0_t3462/a0_t3463;
double a0_t3460 = sin(a0_t3464);
double a0_v3465 = a0_t3460;
a0_s2140 a0_t3466 = a0_v3320;
int32_t a0_t3467 = a0_t3466.a0_m2142;
int32_t a0_t3468 = a0_c2111;
bool a0_t3469 = a0_t3467==a0_t3468;
if (a0_t3469) {
void *a0_p3471 = (void*)&a0_v3328;
double a0_t3474 = a0_v3458;
double a0_t3475 = (double)(0.0);
a0_s685 a0_t3473 = a0_f690(a0_t3474,a0_t3475);
__builtin_memcpy(a0_p3471,&a0_t3473,sizeof(a0_t3473));
void *a0_p3477 = (void*)&a0_v3343;
a0_s685 a0_t3478 = a0_v3328;
__builtin_memcpy(a0_p3477,&a0_t3478,sizeof(a0_t3478));
void *a0_p3480 = (void*)&a0_v3333;
double a0_t3483 = (double)(0.0);
double a0_t3484 = a0_v3465;
double a0_t3485 = -a0_t3484;
a0_s685 a0_t3482 = a0_f690(a0_t3483,a0_t3485);
__builtin_memcpy(a0_p3480,&a0_t3482,sizeof(a0_t3482));
void *a0_p3487 = (void*)&a0_v3338;
a0_s685 a0_t3488 = a0_v3333;
__builtin_memcpy(a0_p3487,&a0_t3488,sizeof(a0_t3488));
}
else {
a0_s2140 a0_t3491 = a0_v3320;
int32_t a0_t3492 = a0_t3491.a0_m2142;
int32_t a0_t3493 = a0_c2113;
bool a0_t3494 = a0_t3492==a0_t3493;
if (a0_t3494) {
void *a0_p3496 = (void*)&a0_v3328;
double a0_t3499 = a0_v3458;
double a0_t3500 = (double)(0.0);
a0_s685 a0_t3498 = a0_f690(a0_t3499,a0_t3500);
__builtin_memcpy(a0_p3496,&a0_t3498,sizeof(a0_t3498));
void *a0_p3502 = (void*)&a0_v3343;
a0_s685 a0_t3503 = a0_v3328;
__builtin_memcpy(a0_p3502,&a0_t3503,sizeof(a0_t3503));
void *a0_p3505 = (void*)&a0_v3333;
double a0_t3508 = a0_v3465;
double a0_t3509 = -a0_t3508;
double a0_t3510 = (double)(0.0);
a0_s685 a0_t3507 = a0_f690(a0_t3509,a0_t3510);
__builtin_memcpy(a0_p3505,&a0_t3507,sizeof(a0_t3507));
void *a0_p3512 = (void*)&a0_v3338;
double a0_t3515 = a0_v3465;
double a0_t3516 = (double)(0.0);
a0_s685 a0_t3514 = a0_f690(a0_t3515,a0_t3516);
__builtin_memcpy(a0_p3512,&a0_t3514,sizeof(a0_t3514));
}
else {
{
void *a0_p3520 = (void*)&a0_v3328;
double a0_t3523 = a0_v3458;
double a0_t3524 = a0_v3465;
double a0_t3525 = -a0_t3524;
a0_s685 a0_t3522 = a0_f690(a0_t3523,a0_t3525);
__builtin_memcpy(a0_p3520,&a0_t3522,sizeof(a0_t3522));
void *a0_p3527 = (void*)&a0_v3343;
double a0_t3530 = a0_v3458;
double a0_t3531 = a0_v3465;
a0_s685 a0_t3529 = a0_f690(a0_t3530,a0_t3531);
__builtin_memcpy(a0_p3527,&a0_t3529,sizeof(a0_t3529));
}
}
}
}
}
}
}
}
a0_s685 a0_t3534 = a0_v3328;
a0_s685 a0_t3535 = a0_v3333;
a0_s685 a0_t3536 = a0_v3338;
a0_s685 a0_t3537 = a0_v3343;
a0_a7361 a0_t3533;
a0_t3533.data[0]=a0_t3534;
a0_t3533.data[1]=a0_t3535;
a0_t3533.data[2]=a0_t3536;
a0_t3533.data[3]=a0_t3537;
return a0_t3533;
}
static void a0_f3539(a0_s2151* a0_v3540,a0_s2140 a0_v3541,uint64_t a0_v3542,uint64_t a0_v3543) {
uint64_t a0_t3545 = (uint64_t)(1ULL);
uint64_t a0_t3546 = (uint64_t)a0_t3545;
a0_s2140 a0_t3547 = a0_v3541;
uint32_t a0_t3548 = a0_t3547.a0_m2143;
uint64_t a0_t3549 = (uint64_t)a0_t3548;
uint64_t a0_t3550 = (uint64_t)((uint64_t)a0_t3546<<((uint64_t)a0_t3549 & 63));
uint64_t a0_v3551 = a0_t3550;
uint64_t a0_t3552 = (uint64_t)(0ULL);
uint64_t a0_v3553 = a0_t3552;
a0_s2140 a0_t3554 = a0_v3541;
int32_t a0_t3555 = a0_t3554.a0_m2142;
int32_t a0_t3556 = a0_c2117;
bool a0_t3557 = a0_t3555>=a0_t3556;
if (a0_t3557) {
void *a0_p3559 = (void*)&a0_v3553;
uint64_t a0_t3560 = (uint64_t)(1ULL);
uint64_t a0_t3561 = (uint64_t)a0_t3560;
a0_s2140 a0_t3562 = a0_v3541;
uint32_t a0_t3563 = a0_t3562.a0_m2144;
uint64_t a0_t3564 = (uint64_t)a0_t3563;
uint64_t a0_t3565 = (uint64_t)((uint64_t)a0_t3561<<((uint64_t)a0_t3564 & 63));
__builtin_memcpy(a0_p3559,&a0_t3565,sizeof(a0_t3565));
}
uint64_t a0_t3568 = a0_v3542;
uint64_t a0_t3569 = a0_v3551;
uint64_t a0_t3570 = a0_t3568|a0_t3569;
uint64_t a0_t3571 = a0_v3553;
uint64_t a0_t3572 = a0_t3570|a0_t3571;
uint64_t a0_v3573 = a0_t3572;
uint64_t a0_t3574 = (uint64_t)(18446744073709551615ULL);
uint64_t a0_t3575 = a0_v3573;
uint64_t a0_t3576 = a0_t3574^a0_t3575;
uint64_t a0_v3577 = a0_t3576;
uint64_t a0_t3578 = a0_v3543;
uint64_t a0_t3579 = a0_v3553;
uint64_t a0_t3580 = a0_t3578|a0_t3579;
uint64_t a0_v3581 = a0_t3580;
uint64_t a0_t3582;
a0_s2140 a0_t3583 = a0_v3541;
int32_t a0_t3584 = a0_t3583.a0_m2142;
int32_t a0_t3585 = a0_c2121;
bool a0_t3586 = a0_t3584==a0_t3585;
if (a0_t3586) {
uint64_t a0_t3588 = a0_v3551;
uint64_t a0_t3589 = a0_v3553;
uint64_t a0_t3590 = a0_t3588|a0_t3589;
a0_t3582 = a0_t3590;goto a0_yield3582;
}
else {
{
uint64_t a0_t3594 = a0_v3551;
a0_t3582 = a0_t3594;goto a0_yield3582;
}
}
a0_yield3582:;
uint64_t a0_v3596 = a0_t3582;
a0_s2140 a0_t3597 = a0_v3541;
int32_t a0_t3598 = a0_t3597.a0_m2142;
int32_t a0_t3599 = a0_c2105;
bool a0_t3600 = a0_t3598==a0_t3599;
bool a0_t3605 = a0_t3600;
if (!a0_t3605) {
a0_s2140 a0_t3601 = a0_v3541;
int32_t a0_t3602 = a0_t3601.a0_m2142;
int32_t a0_t3603 = a0_c2117;
bool a0_t3604 = a0_t3602==a0_t3603;
a0_t3605 = a0_t3604;
}
bool a0_t3610 = a0_t3605;
if (!a0_t3610) {
a0_s2140 a0_t3606 = a0_v3541;
int32_t a0_t3607 = a0_t3606.a0_m2142;
int32_t a0_t3608 = a0_c2121;
bool a0_t3609 = a0_t3607==a0_t3608;
a0_t3610 = a0_t3609;
}
bool a0_v3611 = a0_t3610;
a0_s2140 a0_t3616 = a0_v3541;
a0_a7361 a0_t3615 = a0_f3319(a0_t3616);
a0_a7361 a0_v3617 = a0_t3615;
uint64_t a0_t3618 = a0_v3581;
uint64_t a0_v3619 = a0_t3618;
while (true) {
uint64_t a0_t3620 = a0_v3619;
a0_s2151* a0_t3621 = a0_v3540;
void *a0_p3622 = (uint8_t*)a0_t3621 + 8ULL;
uint64_t a0_t3622;
__builtin_memcpy(&a0_t3622,a0_p3622,sizeof(a0_t3622));
bool a0_t3623 = a0_t3620<a0_t3622;
if (!a0_t3623) break;
{
uint64_t a0_t3625 = a0_v3619;
uint64_t a0_t3626 = a0_v3596;
uint64_t a0_t3627 = a0_t3625^a0_t3626;
uint64_t a0_v3628 = a0_t3627;
a0_s2151* a0_t3629 = a0_v3540;
void *a0_p3630 = (uint8_t*)a0_t3629 + 16ULL;
a0_s685* a0_t3630;
__builtin_memcpy(&a0_t3630,a0_p3630,sizeof(a0_t3630));
uint64_t a0_t3631 = a0_v3619;
void *a0_p3632 = (uint8_t*)a0_t3630 + (intptr_t)a0_t3631 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3632;
__builtin_memcpy(&a0_t3632,a0_p3632,sizeof(a0_t3632));
a0_s685 a0_v3633 = a0_t3632;
a0_s2151* a0_t3634 = a0_v3540;
void *a0_p3635 = (uint8_t*)a0_t3634 + 16ULL;
a0_s685* a0_t3635;
__builtin_memcpy(&a0_t3635,a0_p3635,sizeof(a0_t3635));
uint64_t a0_t3636 = a0_v3628;
void *a0_p3637 = (uint8_t*)a0_t3635 + (intptr_t)a0_t3636 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3637;
__builtin_memcpy(&a0_t3637,a0_p3637,sizeof(a0_t3637));
a0_s685 a0_v3638 = a0_t3637;
bool a0_t3639 = a0_v3611;
if (a0_t3639) {
a0_s2151* a0_t3641 = a0_v3540;
void *a0_p3642 = (uint8_t*)a0_t3641 + 16ULL;
a0_s685* a0_t3642;
__builtin_memcpy(&a0_t3642,a0_p3642,sizeof(a0_t3642));
uint64_t a0_t3643 = a0_v3619;
void *a0_p3644 = (uint8_t*)a0_t3642 + (intptr_t)a0_t3643 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3645 = a0_v3638;
__builtin_memcpy(a0_p3644,&a0_t3645,sizeof(a0_t3645));
a0_s2151* a0_t3647 = a0_v3540;
void *a0_p3648 = (uint8_t*)a0_t3647 + 16ULL;
a0_s685* a0_t3648;
__builtin_memcpy(&a0_t3648,a0_p3648,sizeof(a0_t3648));
uint64_t a0_t3649 = a0_v3628;
void *a0_p3650 = (uint8_t*)a0_t3648 + (intptr_t)a0_t3649 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3651 = a0_v3633;
__builtin_memcpy(a0_p3650,&a0_t3651,sizeof(a0_t3651));
}
else {
a0_s2140 a0_t3654 = a0_v3541;
int32_t a0_t3655 = a0_t3654.a0_m2142;
int32_t a0_t3656 = a0_c2115;
bool a0_t3657 = a0_t3655==a0_t3656;
bool a0_t3662 = a0_t3657;
if (!a0_t3662) {
a0_s2140 a0_t3658 = a0_v3541;
int32_t a0_t3659 = a0_t3658.a0_m2142;
int32_t a0_t3660 = a0_c2109;
bool a0_t3661 = a0_t3659==a0_t3660;
a0_t3662 = a0_t3661;
}
bool a0_t3667 = a0_t3662;
if (!a0_t3667) {
a0_s2140 a0_t3663 = a0_v3541;
int32_t a0_t3664 = a0_t3663.a0_m2142;
int32_t a0_t3665 = a0_c2119;
bool a0_t3666 = a0_t3664==a0_t3665;
a0_t3667 = a0_t3666;
}
if (a0_t3667) {
a0_s2151* a0_t3669 = a0_v3540;
void *a0_p3670 = (uint8_t*)a0_t3669 + 16ULL;
a0_s685* a0_t3670;
__builtin_memcpy(&a0_t3670,a0_p3670,sizeof(a0_t3670));
uint64_t a0_t3671 = a0_v3619;
void *a0_p3672 = (uint8_t*)a0_t3670 + (intptr_t)a0_t3671 * (intptr_t)sizeof(a0_s685);
void *a0_p3675 = (void*)&a0_v3617;
int64_t a0_t3676 = (int64_t)(0ULL);
if((uint64_t)a0_t3676>=4ULL)__builtin_trap();
void *a0_p3677 = (uint8_t*)a0_p3675 + (intptr_t)a0_t3676 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3677;
__builtin_memcpy(&a0_t3677,a0_p3677,sizeof(a0_t3677));
a0_s685 a0_t3678 = a0_v3633;
a0_s685 a0_t3674 = a0_f700(a0_t3677,a0_t3678);
__builtin_memcpy(a0_p3672,&a0_t3674,sizeof(a0_t3674));
a0_s2151* a0_t3680 = a0_v3540;
void *a0_p3681 = (uint8_t*)a0_t3680 + 16ULL;
a0_s685* a0_t3681;
__builtin_memcpy(&a0_t3681,a0_p3681,sizeof(a0_t3681));
uint64_t a0_t3682 = a0_v3628;
void *a0_p3683 = (uint8_t*)a0_t3681 + (intptr_t)a0_t3682 * (intptr_t)sizeof(a0_s685);
void *a0_p3686 = (void*)&a0_v3617;
int64_t a0_t3687 = (int64_t)(3ULL);
if((uint64_t)a0_t3687>=4ULL)__builtin_trap();
void *a0_p3688 = (uint8_t*)a0_p3686 + (intptr_t)a0_t3687 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3688;
__builtin_memcpy(&a0_t3688,a0_p3688,sizeof(a0_t3688));
a0_s685 a0_t3689 = a0_v3638;
a0_s685 a0_t3685 = a0_f700(a0_t3688,a0_t3689);
__builtin_memcpy(a0_p3683,&a0_t3685,sizeof(a0_t3685));
}
else {
a0_s2140 a0_t3692 = a0_v3541;
int32_t a0_t3693 = a0_t3692.a0_m2142;
int32_t a0_t3694 = a0_c2113;
bool a0_t3695 = a0_t3693==a0_t3694;
bool a0_t3700 = a0_t3695;
if (!a0_t3700) {
a0_s2140 a0_t3696 = a0_v3541;
int32_t a0_t3697 = a0_t3696.a0_m2142;
int32_t a0_t3698 = a0_c2103;
bool a0_t3699 = a0_t3697==a0_t3698;
a0_t3700 = a0_t3699;
}
if (a0_t3700) {
a0_s2151* a0_t3702 = a0_v3540;
void *a0_p3703 = (uint8_t*)a0_t3702 + 16ULL;
a0_s685* a0_t3703;
__builtin_memcpy(&a0_t3703,a0_p3703,sizeof(a0_t3703));
uint64_t a0_t3704 = a0_v3619;
void *a0_p3705 = (uint8_t*)a0_t3703 + (intptr_t)a0_t3704 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3710 = a0_v3633;
void *a0_p3711 = (void*)&a0_v3617;
int64_t a0_t3712 = (int64_t)(0ULL);
if((uint64_t)a0_t3712>=4ULL)__builtin_trap();
void *a0_p3713 = (uint8_t*)a0_p3711 + (intptr_t)a0_t3712 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3713;
__builtin_memcpy(&a0_t3713,a0_p3713,sizeof(a0_t3713));
double a0_t3714 = a0_t3713.a0_m688;
a0_s685 a0_t3709 = a0_f757(a0_t3710,a0_t3714);
a0_s685 a0_t3717 = a0_v3638;
void *a0_p3718 = (void*)&a0_v3617;
int64_t a0_t3719 = (int64_t)(1ULL);
if((uint64_t)a0_t3719>=4ULL)__builtin_trap();
void *a0_p3720 = (uint8_t*)a0_p3718 + (intptr_t)a0_t3719 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3720;
__builtin_memcpy(&a0_t3720,a0_p3720,sizeof(a0_t3720));
double a0_t3721 = a0_t3720.a0_m688;
a0_s685 a0_t3716 = a0_f757(a0_t3717,a0_t3721);
a0_s685 a0_t3707 = a0_f729(a0_t3709,a0_t3716);
__builtin_memcpy(a0_p3705,&a0_t3707,sizeof(a0_t3707));
a0_s2151* a0_t3723 = a0_v3540;
void *a0_p3724 = (uint8_t*)a0_t3723 + 16ULL;
a0_s685* a0_t3724;
__builtin_memcpy(&a0_t3724,a0_p3724,sizeof(a0_t3724));
uint64_t a0_t3725 = a0_v3628;
void *a0_p3726 = (uint8_t*)a0_t3724 + (intptr_t)a0_t3725 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3731 = a0_v3633;
void *a0_p3732 = (void*)&a0_v3617;
int64_t a0_t3733 = (int64_t)(2ULL);
if((uint64_t)a0_t3733>=4ULL)__builtin_trap();
void *a0_p3734 = (uint8_t*)a0_p3732 + (intptr_t)a0_t3733 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3734;
__builtin_memcpy(&a0_t3734,a0_p3734,sizeof(a0_t3734));
double a0_t3735 = a0_t3734.a0_m688;
a0_s685 a0_t3730 = a0_f757(a0_t3731,a0_t3735);
a0_s685 a0_t3738 = a0_v3638;
void *a0_p3739 = (void*)&a0_v3617;
int64_t a0_t3740 = (int64_t)(3ULL);
if((uint64_t)a0_t3740>=4ULL)__builtin_trap();
void *a0_p3741 = (uint8_t*)a0_p3739 + (intptr_t)a0_t3740 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3741;
__builtin_memcpy(&a0_t3741,a0_p3741,sizeof(a0_t3741));
double a0_t3742 = a0_t3741.a0_m688;
a0_s685 a0_t3737 = a0_f757(a0_t3738,a0_t3742);
a0_s685 a0_t3728 = a0_f729(a0_t3730,a0_t3737);
__builtin_memcpy(a0_p3726,&a0_t3728,sizeof(a0_t3728));
}
else {
{
a0_s2151* a0_t3746 = a0_v3540;
void *a0_p3747 = (uint8_t*)a0_t3746 + 16ULL;
a0_s685* a0_t3747;
__builtin_memcpy(&a0_t3747,a0_p3747,sizeof(a0_t3747));
uint64_t a0_t3748 = a0_v3619;
void *a0_p3749 = (uint8_t*)a0_t3747 + (intptr_t)a0_t3748 * (intptr_t)sizeof(a0_s685);
void *a0_p3752 = (void*)&a0_v3617;
int64_t a0_t3753 = (int64_t)(0ULL);
if((uint64_t)a0_t3753>=4ULL)__builtin_trap();
void *a0_p3754 = (uint8_t*)a0_p3752 + (intptr_t)a0_t3753 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3754;
__builtin_memcpy(&a0_t3754,a0_p3754,sizeof(a0_t3754));
a0_s685 a0_t3755 = a0_v3633;
void *a0_p3756 = (void*)&a0_v3617;
int64_t a0_t3757 = (int64_t)(1ULL);
if((uint64_t)a0_t3757>=4ULL)__builtin_trap();
void *a0_p3758 = (uint8_t*)a0_p3756 + (intptr_t)a0_t3757 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3758;
__builtin_memcpy(&a0_t3758,a0_p3758,sizeof(a0_t3758));
a0_s685 a0_t3759 = a0_v3638;
a0_s685 a0_t3751 = a0_f849(a0_t3754,a0_t3755,a0_t3758,a0_t3759);
__builtin_memcpy(a0_p3749,&a0_t3751,sizeof(a0_t3751));
a0_s2151* a0_t3761 = a0_v3540;
void *a0_p3762 = (uint8_t*)a0_t3761 + 16ULL;
a0_s685* a0_t3762;
__builtin_memcpy(&a0_t3762,a0_p3762,sizeof(a0_t3762));
uint64_t a0_t3763 = a0_v3628;
void *a0_p3764 = (uint8_t*)a0_t3762 + (intptr_t)a0_t3763 * (intptr_t)sizeof(a0_s685);
void *a0_p3767 = (void*)&a0_v3617;
int64_t a0_t3768 = (int64_t)(2ULL);
if((uint64_t)a0_t3768>=4ULL)__builtin_trap();
void *a0_p3769 = (uint8_t*)a0_p3767 + (intptr_t)a0_t3768 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3769;
__builtin_memcpy(&a0_t3769,a0_p3769,sizeof(a0_t3769));
a0_s685 a0_t3770 = a0_v3633;
void *a0_p3771 = (void*)&a0_v3617;
int64_t a0_t3772 = (int64_t)(3ULL);
if((uint64_t)a0_t3772>=4ULL)__builtin_trap();
void *a0_p3773 = (uint8_t*)a0_p3771 + (intptr_t)a0_t3772 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3773;
__builtin_memcpy(&a0_t3773,a0_p3773,sizeof(a0_t3773));
a0_s685 a0_t3774 = a0_v3638;
a0_s685 a0_t3766 = a0_f849(a0_t3769,a0_t3770,a0_t3773,a0_t3774);
__builtin_memcpy(a0_p3764,&a0_t3766,sizeof(a0_t3766));
}
}
}
}
void *a0_p3776 = (void*)&a0_v3619;
uint64_t a0_t3777 = a0_v3619;
uint64_t a0_t3778 = a0_v3573;
uint64_t a0_t3779 = a0_t3777|a0_t3778;
uint64_t a0_t3780 = (uint64_t)(1ULL);
uint64_t a0_t3781 = (uint64_t)((uint64_t)a0_t3779+(uint64_t)a0_t3780);
uint64_t a0_t3782 = a0_v3577;
uint64_t a0_t3783 = a0_t3781&a0_t3782;
uint64_t a0_t3784 = a0_v3581;
uint64_t a0_t3785 = a0_t3783|a0_t3784;
__builtin_memcpy(a0_p3776,&a0_t3785,sizeof(a0_t3785));
}
}
}
static void a0_f3788(a0_s2151* a0_v3789,a0_s2146* a0_v3790,uint64_t a0_v3791,double a0_v3792) {
a0_s2151* a0_t3794 = a0_v3789;
void *a0_p3795 = (uint8_t*)a0_t3794 + 8ULL;
uint64_t a0_t3795;
__builtin_memcpy(&a0_t3795,a0_p3795,sizeof(a0_t3795));
uint64_t a0_t3796 = (uint64_t)(1ULL);
uint64_t a0_t3797 = (uint64_t)((uint64_t)a0_t3795-(uint64_t)a0_t3796);
uint64_t a0_v3798 = a0_t3797;
uint64_t a0_t3799 = (uint64_t)(0ULL);
uint64_t a0_v3800 = a0_t3799;
while (true) {
uint64_t a0_t3801 = a0_v3800;
a0_s2146* a0_t3802 = a0_v3790;
void *a0_p3803 = (uint8_t*)a0_t3802 + 8ULL;
a0_s2149 a0_t3803;
__builtin_memcpy(&a0_t3803,a0_p3803,sizeof(a0_t3803));
uint64_t a0_t3804 = a0_t3803.a0_m7320;
bool a0_t3805 = a0_t3801<a0_t3804;
if (!a0_t3805) break;
{
a0_s2146* a0_t3807 = a0_v3790;
void *a0_p3808 = (uint8_t*)a0_t3807 + 8ULL;
a0_s2149 a0_t3808;
__builtin_memcpy(&a0_t3808,a0_p3808,sizeof(a0_t3808));
a0_s2140* a0_t3809 = a0_t3808.a0_m7319;
uint64_t a0_t3810 = a0_v3800;
void *a0_p3811 = (uint8_t*)a0_t3809 + (intptr_t)a0_t3810 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t3811;
__builtin_memcpy(&a0_t3811,a0_p3811,sizeof(a0_t3811));
a0_s2140 a0_v3812 = a0_t3811;
uint64_t a0_t3813 = (uint64_t)(1ULL);
uint64_t a0_t3814 = (uint64_t)a0_t3813;
a0_s2140 a0_t3815 = a0_v3812;
uint32_t a0_t3816 = a0_t3815.a0_m2143;
uint64_t a0_t3817 = (uint64_t)a0_t3816;
uint64_t a0_t3818 = (uint64_t)((uint64_t)a0_t3814<<((uint64_t)a0_t3817 & 63));
uint64_t a0_v3819 = a0_t3818;
a0_s2140 a0_t3820 = a0_v3812;
int32_t a0_t3821 = a0_t3820.a0_m2142;
int32_t a0_t3822 = a0_c2117;
bool a0_t3823 = a0_t3821>=a0_t3822;
if (a0_t3823) {
void *a0_p3825 = (void*)&a0_v3819;
uint64_t a0_t3826 = a0_v3819;
uint64_t a0_t3827 = (uint64_t)(1ULL);
uint64_t a0_t3828 = (uint64_t)a0_t3827;
a0_s2140 a0_t3829 = a0_v3812;
uint32_t a0_t3830 = a0_t3829.a0_m2144;
uint64_t a0_t3831 = (uint64_t)a0_t3830;
uint64_t a0_t3832 = (uint64_t)((uint64_t)a0_t3828<<((uint64_t)a0_t3831 & 63));
uint64_t a0_t3833 = a0_t3826|a0_t3832;
__builtin_memcpy(a0_p3825,&a0_t3833,sizeof(a0_t3833));
}
void *a0_p3836 = (void*)&a0_v3798;
uint64_t a0_t3837 = a0_v3798;
uint64_t a0_t3838 = a0_v3798;
uint64_t a0_t3839 = a0_v3819;
uint64_t a0_t3840 = a0_t3838&a0_t3839;
uint64_t a0_t3841 = a0_t3837^a0_t3840;
__builtin_memcpy(a0_p3836,&a0_t3841,sizeof(a0_t3841));
a0_s2151* a0_t3845 = a0_v3789;
a0_s2140 a0_t3846 = a0_v3812;
uint64_t a0_t3847 = a0_v3798;
uint64_t a0_t3848 = (uint64_t)(0ULL);
a0_f3539(a0_t3845,a0_t3846,a0_t3847,a0_t3848);
a0_unit a0_t3844 = {};
uint64_t a0_t3850 = a0_v3800;
uint64_t a0_t3851 = a0_v3791;
bool a0_t3852 = a0_t3850==a0_t3851;
if (a0_t3852) {
void *a0_p3854 = (void*)&a0_v3812;
void *a0_p3855 = (uint8_t*)a0_p3854 + 16ULL;
double a0_t3856 = a0_v3792;
__builtin_memcpy(a0_p3855,&a0_t3856,sizeof(a0_t3856));
a0_s2151* a0_t3860 = a0_v3789;
a0_s2140 a0_t3861 = a0_v3812;
uint64_t a0_t3862 = a0_v3798;
uint64_t a0_t3863 = (uint64_t)(0ULL);
a0_f3539(a0_t3860,a0_t3861,a0_t3862,a0_t3863);
a0_unit a0_t3859 = {};
}
void *a0_p3866 = (void*)&a0_v3800;
uint64_t a0_t3866;
__builtin_memcpy(&a0_t3866,a0_p3866,sizeof(a0_t3866));
uint64_t a0_t3867 = (uint64_t)(1ULL);
uint64_t a0_t3868 = (uint64_t)((uint64_t)a0_t3866+(uint64_t)a0_t3867);
__builtin_memcpy(a0_p3866,&a0_t3868,sizeof(a0_t3868));
}
}
}
static bool a0_f3870(a0_s2151* a0_v3871) {
a0_s2151* a0_t3873 = a0_v3871;
uint64_t a0_t3874 = (uint64_t)(0ULL);
a0_s2151* a0_t3875 = (a0_s2151*)(uintptr_t)a0_t3874;
bool a0_t3876 = a0_t3873==a0_t3875;
bool a0_t3882 = a0_t3876;
if (!a0_t3882) {
a0_s2151* a0_t3877 = a0_v3871;
void *a0_p3878 = (uint8_t*)a0_t3877 + 16ULL;
a0_s685* a0_t3878;
__builtin_memcpy(&a0_t3878,a0_p3878,sizeof(a0_t3878));
uint64_t a0_t3879 = (uint64_t)(0ULL);
a0_s685* a0_t3880 = (a0_s685*)(uintptr_t)a0_t3879;
bool a0_t3881 = a0_t3878==a0_t3880;
a0_t3882 = a0_t3881;
}
bool a0_t3887 = a0_t3882;
if (!a0_t3887) {
a0_s2151* a0_t3883 = a0_v3871;
void *a0_p3884 = (uint8_t*)a0_t3883 + 0ULL;
uint32_t a0_t3884;
__builtin_memcpy(&a0_t3884,a0_p3884,sizeof(a0_t3884));
uint32_t a0_t3885 = (uint32_t)(0ULL);
bool a0_t3886 = a0_t3884==a0_t3885;
a0_t3887 = a0_t3886;
}
bool a0_t3892 = a0_t3887;
if (!a0_t3892) {
a0_s2151* a0_t3888 = a0_v3871;
void *a0_p3889 = (uint8_t*)a0_t3888 + 0ULL;
uint32_t a0_t3889;
__builtin_memcpy(&a0_t3889,a0_p3889,sizeof(a0_t3889));
uint32_t a0_t3890 = (uint32_t)(62ULL);
bool a0_t3891 = a0_t3889>a0_t3890;
a0_t3892 = a0_t3891;
}
if (a0_t3892) {
bool a0_t3894 = false;
return a0_t3894;
}
int64_t a0_t3897 = (int64_t)(1ULL);
int64_t a0_t3898 = (int64_t)(0ULL-(uint64_t)a0_t3897);
int64_t a0_t3899 = (int64_t)a0_t3898;
uint64_t a0_t3900 = (uint64_t)a0_t3899;
uint64_t a0_t3901 = (uint64_t)(1ULL);
uint64_t a0_t3902 = a0_t3900 >> ((uint64_t)a0_t3901 & 63);
uint64_t a0_t3903 = (uint64_t)a0_t3902;
uint64_t a0_v3904 = a0_t3903;
a0_s2151* a0_t3905 = a0_v3871;
void *a0_p3906 = (uint8_t*)a0_t3905 + 8ULL;
uint64_t a0_t3906;
__builtin_memcpy(&a0_t3906,a0_p3906,sizeof(a0_t3906));
uint64_t a0_t3907 = (uint64_t)(1ULL);
uint64_t a0_t3908 = (uint64_t)a0_t3907;
a0_s2151* a0_t3909 = a0_v3871;
void *a0_p3910 = (uint8_t*)a0_t3909 + 0ULL;
uint32_t a0_t3910;
__builtin_memcpy(&a0_t3910,a0_p3910,sizeof(a0_t3910));
uint64_t a0_t3911 = (uint64_t)a0_t3910;
uint64_t a0_t3912 = (uint64_t)((uint64_t)a0_t3908<<((uint64_t)a0_t3911 & 63));
bool a0_t3913 = a0_t3906==a0_t3912;
bool a0_t3921 = a0_t3913;
if (a0_t3921) {
a0_s2151* a0_t3914 = a0_v3871;
void *a0_p3915 = (uint8_t*)a0_t3914 + 8ULL;
uint64_t a0_t3915;
__builtin_memcpy(&a0_t3915,a0_p3915,sizeof(a0_t3915));
uint64_t a0_t3916 = a0_v3904;
uint64_t a0_t3917 = (uint64_t)sizeof(a0_s685);
uint64_t a0_t3918 = (uint64_t)a0_t3917;
uint64_t a0_t3919 = (uint64_t)a0_udiv(a0_t3916,a0_t3918,64,0);
bool a0_t3920 = a0_t3915<=a0_t3919;
a0_t3921 = a0_t3920;
}
return a0_t3921;
}
static int32_t a0_f3923(a0_s2151* a0_v3924,a0_s2140 a0_v3925) {
a0_s2151* a0_t3929 = a0_v3924;
bool a0_t3928 = a0_f3870(a0_t3929);
bool a0_t3930 = !a0_t3928;
bool a0_t3937 = a0_t3930;
if (!a0_t3937) {
a0_s2151* a0_t3933 = a0_v3924;
void *a0_p3934 = (uint8_t*)a0_t3933 + 0ULL;
uint32_t a0_t3934;
__builtin_memcpy(&a0_t3934,a0_p3934,sizeof(a0_t3934));
a0_s2140 a0_t3935 = a0_v3925;
bool a0_t3932 = a0_f2894(a0_t3934,a0_t3935);
bool a0_t3936 = !a0_t3932;
a0_t3937 = a0_t3936;
}
if (a0_t3937) {
int32_t a0_t3939 = a0_c2123;
return a0_t3939;
}
a0_s2151* a0_t3944 = a0_v3924;
a0_s2140 a0_t3945 = a0_v3925;
uint64_t a0_t3946 = (uint64_t)(0ULL);
uint64_t a0_t3947 = (uint64_t)(0ULL);
a0_f3539(a0_t3944,a0_t3945,a0_t3946,a0_t3947);
a0_unit a0_t3943 = {};
int32_t a0_t3949 = (int32_t)(0ULL);
return a0_t3949;
}
static int32_t a0_f3951(a0_s2151* a0_v3952,a0_s2140 a0_v3953,uint64_t a0_v3954,uint64_t a0_v3955) {
a0_s2151* a0_t3959 = a0_v3952;
bool a0_t3958 = a0_f3870(a0_t3959);
bool a0_t3960 = !a0_t3958;
bool a0_t3967 = a0_t3960;
if (!a0_t3967) {
a0_s2151* a0_t3963 = a0_v3952;
void *a0_p3964 = (uint8_t*)a0_t3963 + 0ULL;
uint32_t a0_t3964;
__builtin_memcpy(&a0_t3964,a0_p3964,sizeof(a0_t3964));
a0_s2140 a0_t3965 = a0_v3953;
bool a0_t3962 = a0_f2894(a0_t3964,a0_t3965);
bool a0_t3966 = !a0_t3962;
a0_t3967 = a0_t3966;
}
bool a0_t3972 = a0_t3967;
if (!a0_t3972) {
uint64_t a0_t3968 = a0_v3954;
a0_s2151* a0_t3969 = a0_v3952;
void *a0_p3970 = (uint8_t*)a0_t3969 + 8ULL;
uint64_t a0_t3970;
__builtin_memcpy(&a0_t3970,a0_p3970,sizeof(a0_t3970));
bool a0_t3971 = a0_t3968>=a0_t3970;
a0_t3972 = a0_t3971;
}
bool a0_t3978 = a0_t3972;
if (!a0_t3978) {
uint64_t a0_t3973 = a0_v3955;
uint64_t a0_t3974 = a0_v3954;
uint64_t a0_t3975 = a0_t3973&a0_t3974;
uint64_t a0_t3976 = a0_v3955;
bool a0_t3977 = a0_t3975!=a0_t3976;
a0_t3978 = a0_t3977;
}
bool a0_t3989 = a0_t3978;
if (!a0_t3989) {
uint64_t a0_t3979 = a0_v3954;
uint64_t a0_t3980 = (uint64_t)(1ULL);
uint64_t a0_t3981 = (uint64_t)a0_t3980;
a0_s2140 a0_t3982 = a0_v3953;
uint32_t a0_t3983 = a0_t3982.a0_m2143;
uint64_t a0_t3984 = (uint64_t)a0_t3983;
uint64_t a0_t3985 = (uint64_t)((uint64_t)a0_t3981<<((uint64_t)a0_t3984 & 63));
uint64_t a0_t3986 = a0_t3979&a0_t3985;
uint64_t a0_t3987 = (uint64_t)(0ULL);
bool a0_t3988 = a0_t3986!=a0_t3987;
a0_t3989 = a0_t3988;
}
bool a0_t4005 = a0_t3989;
if (!a0_t4005) {
a0_s2140 a0_t3990 = a0_v3953;
int32_t a0_t3991 = a0_t3990.a0_m2142;
int32_t a0_t3992 = a0_c2117;
bool a0_t3993 = a0_t3991>=a0_t3992;
bool a0_t4004 = a0_t3993;
if (a0_t4004) {
uint64_t a0_t3994 = a0_v3954;
uint64_t a0_t3995 = (uint64_t)(1ULL);
uint64_t a0_t3996 = (uint64_t)a0_t3995;
a0_s2140 a0_t3997 = a0_v3953;
uint32_t a0_t3998 = a0_t3997.a0_m2144;
uint64_t a0_t3999 = (uint64_t)a0_t3998;
uint64_t a0_t4000 = (uint64_t)((uint64_t)a0_t3996<<((uint64_t)a0_t3999 & 63));
uint64_t a0_t4001 = a0_t3994&a0_t4000;
uint64_t a0_t4002 = (uint64_t)(0ULL);
bool a0_t4003 = a0_t4001!=a0_t4002;
a0_t4004 = a0_t4003;
}
a0_t4005 = a0_t4004;
}
if (a0_t4005) {
int32_t a0_t4007 = a0_c2123;
return a0_t4007;
}
a0_s2151* a0_t4012 = a0_v3952;
a0_s2140 a0_t4013 = a0_v3953;
uint64_t a0_t4014 = a0_v3954;
uint64_t a0_t4015 = a0_v3955;
a0_f3539(a0_t4012,a0_t4013,a0_t4014,a0_t4015);
a0_unit a0_t4011 = {};
int32_t a0_t4017 = (int32_t)(0ULL);
return a0_t4017;
}
static a0_s3179 a0_f4019(a0_s2146* a0_v4020,uint32_t a0_v4021,uint64_t a0_v4022,double a0_v4023) {
a0_s2146* a0_t4027 = a0_v4020;
bool a0_t4026 = a0_f3115(a0_t4027);
bool a0_t4028 = !a0_t4026;
if (a0_t4028) {
int32_t a0_t4032 = a0_c2123;
a0_s3179 a0_t4031;__builtin_memset(&a0_t4031,0,sizeof(a0_t4031));
a0_t4031.tag=1U;
a0_t4031.payload.v1.a0_m7359=a0_t4032;
return a0_t4031;
}
a0_s2151* a0_t4040;
{
a0_s2146* a0_t4037 = a0_v4020;
void *a0_p4038 = (uint8_t*)a0_t4037 + 0ULL;
uint32_t a0_t4038;
__builtin_memcpy(&a0_t4038,a0_p4038,sizeof(a0_t4038));
uint32_t a0_t4039 = a0_v4021;
a0_s3179 a0_t4036 = a0_f3176(a0_t4038,a0_t4039);
a0_s3179 a0_v7861 = a0_t4036;
a0_s3179 a0_t7870 = a0_v7861;
uint32_t a0_t7867 = a0_t7870.tag;
uint32_t a0_t7868 = (uint32_t)(1ULL);
bool a0_t7869 = a0_t7867==a0_t7868;
if (a0_t7869) {
a0_s3179 a0_t7873 = a0_v7861;
int32_t a0_t7872 = a0_t7873.payload.v1.a0_m7359;
a0_s3179 a0_t7864;__builtin_memset(&a0_t7864,0,sizeof(a0_t7864));
a0_t7864.tag=1U;
a0_t7864.payload.v1.a0_m7359=a0_t7872;
return a0_t7864;
}
a0_s3179 a0_t7875 = a0_v7861;
a0_s2151* a0_t7874 = a0_t7875.payload.v0.a0_m7357;
a0_t4040 = a0_t7874;goto a0_yield4040;
}
a0_yield4040:;
a0_s2151* a0_v4041 = a0_t4040;
a0_s2151* a0_t4044 = a0_v4041;
a0_s2146* a0_t4045 = a0_v4020;
uint64_t a0_t4046 = a0_v4022;
double a0_t4047 = a0_v4023;
a0_f3788(a0_t4044,a0_t4045,a0_t4046,a0_t4047);
a0_unit a0_t4043 = {};
a0_s2151* a0_t4051 = a0_v4041;
a0_s3179 a0_t4050;__builtin_memset(&a0_t4050,0,sizeof(a0_t4050));
a0_t4050.tag=0U;
a0_t4050.payload.v0.a0_m7357=a0_t4051;
return a0_t4050;
}
static a0_s3179 a0_f4053(a0_s2146* a0_v4054,uint32_t a0_v4055) {
a0_s2146* a0_t4057 = a0_v4054;
uint64_t a0_t4058 = (uint64_t)(0ULL);
a0_s2146* a0_t4059 = (a0_s2146*)(uintptr_t)a0_t4058;
bool a0_t4060 = a0_t4057==a0_t4059;
if (a0_t4060) {
int32_t a0_t4064 = a0_c2123;
a0_s3179 a0_t4063;__builtin_memset(&a0_t4063,0,sizeof(a0_t4063));
a0_t4063.tag=1U;
a0_t4063.payload.v1.a0_m7359=a0_t4064;
return a0_t4063;
}
a0_s2146* a0_t4069 = a0_v4054;
uint32_t a0_t4070 = a0_v4055;
a0_s2146* a0_t4071 = a0_v4054;
void *a0_p4072 = (uint8_t*)a0_t4071 + 8ULL;
a0_s2149 a0_t4072;
__builtin_memcpy(&a0_t4072,a0_p4072,sizeof(a0_t4072));
uint64_t a0_t4073 = a0_t4072.a0_m7320;
double a0_t4074 = (double)(0.0);
a0_s3179 a0_t4068 = a0_f4019(a0_t4069,a0_t4070,a0_t4073,a0_t4074);
return a0_t4068;
}
static a0_s4079 a0_f4076(a0_s2151* a0_v4077,uint64_t a0_v4078) {
a0_s2151* a0_t4083 = a0_v4077;
bool a0_t4082 = a0_f3870(a0_t4083);
bool a0_t4084 = !a0_t4082;
bool a0_t4089 = a0_t4084;
if (!a0_t4089) {
uint64_t a0_t4085 = a0_v4078;
a0_s2151* a0_t4086 = a0_v4077;
void *a0_p4087 = (uint8_t*)a0_t4086 + 8ULL;
uint64_t a0_t4087;
__builtin_memcpy(&a0_t4087,a0_p4087,sizeof(a0_t4087));
bool a0_t4088 = a0_t4085>=a0_t4087;
a0_t4089 = a0_t4088;
}
if (a0_t4089) {
int32_t a0_t4093 = a0_c2123;
a0_s4079 a0_t4092;__builtin_memset(&a0_t4092,0,sizeof(a0_t4092));
a0_t4092.tag=1U;
a0_t4092.payload.v1.a0_m7365=a0_t4093;
return a0_t4092;
}
a0_s2151* a0_t4096 = a0_v4077;
void *a0_p4097 = (uint8_t*)a0_t4096 + 16ULL;
a0_s685* a0_t4097;
__builtin_memcpy(&a0_t4097,a0_p4097,sizeof(a0_t4097));
uint64_t a0_t4098 = a0_v4078;
void *a0_p4099 = (uint8_t*)a0_t4097 + (intptr_t)a0_t4098 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4099;
__builtin_memcpy(&a0_t4099,a0_p4099,sizeof(a0_t4099));
a0_s685 a0_v4100 = a0_t4099;
a0_s685 a0_t4103 = a0_v4100;
double a0_t4104 = a0_t4103.a0_m688;
a0_s685 a0_t4105 = a0_v4100;
double a0_t4106 = a0_t4105.a0_m688;
double a0_t4107 = a0_t4104*a0_t4106;
a0_s685 a0_t4108 = a0_v4100;
double a0_t4109 = a0_t4108.a0_m689;
a0_s685 a0_t4110 = a0_v4100;
double a0_t4111 = a0_t4110.a0_m689;
double a0_t4112 = a0_t4109*a0_t4111;
double a0_t4113 = a0_t4107+a0_t4112;
a0_s4079 a0_t4102;__builtin_memset(&a0_t4102,0,sizeof(a0_t4102));
a0_t4102.tag=0U;
a0_t4102.payload.v0.a0_m7363=a0_t4113;
return a0_t4102;
}
static a0_s1938 a0_f4115(a0_s2151* a0_v4116,uint32_t* a0_v4117,uint32_t a0_v4118,double* a0_v4119,uint64_t a0_v4120) {
a0_s2151* a0_t4124 = a0_v4116;
bool a0_t4123 = a0_f3870(a0_t4124);
bool a0_t4125 = !a0_t4123;
if (a0_t4125) {
int32_t a0_t4129 = a0_c2123;
a0_s1938 a0_t4128;__builtin_memset(&a0_t4128,0,sizeof(a0_t4128));
a0_t4128.tag=1U;
a0_t4128.payload.v1.a0_m7331=a0_t4129;
return a0_t4128;
}
a0_s892 a0_t4140;
{
a0_s2151* a0_t4134 = a0_v4116;
void *a0_p4135 = (uint8_t*)a0_t4134 + 0ULL;
uint32_t a0_t4135;
__builtin_memcpy(&a0_t4135,a0_p4135,sizeof(a0_t4135));
uint32_t* a0_t4136 = a0_v4117;
uint32_t a0_t4137 = a0_v4118;
double* a0_t4138 = a0_v4119;
uint64_t a0_t4139 = a0_v4120;
a0_s907 a0_t4133 = a0_f898(a0_t4135,a0_t4136,a0_t4137,a0_t4138,a0_t4139);
a0_s907 a0_v7876 = a0_t4133;
a0_s907 a0_t7885 = a0_v7876;
uint32_t a0_t7882 = a0_t7885.tag;
uint32_t a0_t7883 = (uint32_t)(1ULL);
bool a0_t7884 = a0_t7882==a0_t7883;
if (a0_t7884) {
a0_s907 a0_t7888 = a0_v7876;
int32_t a0_t7887 = a0_t7888.payload.v1.a0_m7369;
a0_s1938 a0_t7879;__builtin_memset(&a0_t7879,0,sizeof(a0_t7879));
a0_t7879.tag=1U;
a0_t7879.payload.v1.a0_m7331=a0_t7887;
return a0_t7879;
}
a0_s907 a0_t7890 = a0_v7876;
a0_s892 a0_t7889 = a0_t7890.payload.v0.a0_m7367;
a0_t4140 = a0_t7889;goto a0_yield4140;
}
a0_yield4140:;
a0_s892 a0_v4141 = a0_t4140;
uint64_t a0_t4142 = (uint64_t)(0ULL);
uint64_t a0_v4143 = a0_t4142;
while (true) {
uint64_t a0_t4144 = a0_v4143;
a0_s2151* a0_t4145 = a0_v4116;
void *a0_p4146 = (uint8_t*)a0_t4145 + 8ULL;
uint64_t a0_t4146;
__builtin_memcpy(&a0_t4146,a0_p4146,sizeof(a0_t4146));
bool a0_t4147 = a0_t4144<a0_t4146;
if (!a0_t4147) break;
{
a0_s2151* a0_t4149 = a0_v4116;
void *a0_p4150 = (uint8_t*)a0_t4149 + 16ULL;
a0_s685* a0_t4150;
__builtin_memcpy(&a0_t4150,a0_p4150,sizeof(a0_t4150));
uint64_t a0_t4151 = a0_v4143;
void *a0_p4152 = (uint8_t*)a0_t4150 + (intptr_t)a0_t4151 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4152;
__builtin_memcpy(&a0_t4152,a0_p4152,sizeof(a0_t4152));
a0_s685 a0_v4153 = a0_t4152;
void *a0_p4156 = (void*)&a0_v4141;
a0_s892* a0_t4157 = a0_p4156;
a0_s892* a0_t4158 = (a0_s892*)a0_t4157;
uint64_t a0_t4159 = a0_v4143;
a0_s685 a0_t4160 = a0_v4153;
double a0_t4161 = a0_t4160.a0_m688;
a0_s685 a0_t4162 = a0_v4153;
double a0_t4163 = a0_t4162.a0_m689;
double* a0_t4164 = a0_v4119;
a0_f1035(a0_t4158,a0_t4159,a0_t4161,a0_t4163,a0_t4164);
a0_unit a0_t4155 = {};
void *a0_p4166 = (void*)&a0_v4143;
uint64_t a0_t4166;
__builtin_memcpy(&a0_t4166,a0_p4166,sizeof(a0_t4166));
uint64_t a0_t4167 = (uint64_t)(1ULL);
uint64_t a0_t4168 = (uint64_t)((uint64_t)a0_t4166+(uint64_t)a0_t4167);
__builtin_memcpy(a0_p4166,&a0_t4168,sizeof(a0_t4168));
}
}
a0_unit a0_t4172 = {};
a0_s1938 a0_t4171;__builtin_memset(&a0_t4171,0,sizeof(a0_t4171));
a0_t4171.tag=0U;
a0_t4171.payload.v0.a0_m7329=a0_t4172;
return a0_t4171;
}
static a0_s4079 a0_f4174(a0_s2151* a0_v4175,uint32_t a0_v4176,int32_t a0_v4177) {
a0_s2151* a0_t4181 = a0_v4175;
bool a0_t4180 = a0_f3870(a0_t4181);
bool a0_t4182 = !a0_t4180;
bool a0_t4187 = a0_t4182;
if (!a0_t4187) {
uint32_t a0_t4183 = a0_v4176;
a0_s2151* a0_t4184 = a0_v4175;
void *a0_p4185 = (uint8_t*)a0_t4184 + 0ULL;
uint32_t a0_t4185;
__builtin_memcpy(&a0_t4185,a0_p4185,sizeof(a0_t4185));
bool a0_t4186 = a0_t4183>=a0_t4185;
a0_t4187 = a0_t4186;
}
bool a0_t4191 = a0_t4187;
if (!a0_t4191) {
int32_t a0_t4188 = a0_v4177;
int32_t a0_t4189 = (int32_t)(0ULL);
bool a0_t4190 = a0_t4188<a0_t4189;
a0_t4191 = a0_t4190;
}
bool a0_t4195 = a0_t4191;
if (!a0_t4195) {
int32_t a0_t4192 = a0_v4177;
int32_t a0_t4193 = (int32_t)(2ULL);
bool a0_t4194 = a0_t4192>a0_t4193;
a0_t4195 = a0_t4194;
}
if (a0_t4195) {
int32_t a0_t4199 = a0_c2123;
a0_s4079 a0_t4198;__builtin_memset(&a0_t4198,0,sizeof(a0_t4198));
a0_t4198.tag=1U;
a0_t4198.payload.v1.a0_m7365=a0_t4199;
return a0_t4198;
}
uint64_t a0_t4202 = (uint64_t)(1ULL);
uint64_t a0_t4203 = (uint64_t)a0_t4202;
uint32_t a0_t4204 = a0_v4176;
uint64_t a0_t4205 = (uint64_t)a0_t4204;
uint64_t a0_t4206 = (uint64_t)((uint64_t)a0_t4203<<((uint64_t)a0_t4205 & 63));
uint64_t a0_v4207 = a0_t4206;
double a0_t4208 = (double)(0.0);
double a0_v4209 = a0_t4208;
uint64_t a0_t4210 = (uint64_t)(0ULL);
uint64_t a0_v4211 = a0_t4210;
while (true) {
uint64_t a0_t4212 = a0_v4211;
a0_s2151* a0_t4213 = a0_v4175;
void *a0_p4214 = (uint8_t*)a0_t4213 + 8ULL;
uint64_t a0_t4214;
__builtin_memcpy(&a0_t4214,a0_p4214,sizeof(a0_t4214));
bool a0_t4215 = a0_t4212<a0_t4214;
if (!a0_t4215) break;
{
uint64_t a0_t4217 = a0_v4211;
uint64_t a0_t4218 = a0_v4207;
uint64_t a0_t4219 = a0_t4217&a0_t4218;
uint64_t a0_t4220 = (uint64_t)(0ULL);
bool a0_t4221 = a0_t4219==a0_t4220;
if (a0_t4221) {
a0_s2151* a0_t4223 = a0_v4175;
void *a0_p4224 = (uint8_t*)a0_t4223 + 16ULL;
a0_s685* a0_t4224;
__builtin_memcpy(&a0_t4224,a0_p4224,sizeof(a0_t4224));
uint64_t a0_t4225 = a0_v4211;
void *a0_p4226 = (uint8_t*)a0_t4224 + (intptr_t)a0_t4225 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4226;
__builtin_memcpy(&a0_t4226,a0_p4226,sizeof(a0_t4226));
a0_s685 a0_v4227 = a0_t4226;
a0_s2151* a0_t4228 = a0_v4175;
void *a0_p4229 = (uint8_t*)a0_t4228 + 16ULL;
a0_s685* a0_t4229;
__builtin_memcpy(&a0_t4229,a0_p4229,sizeof(a0_t4229));
uint64_t a0_t4230 = a0_v4211;
uint64_t a0_t4231 = a0_v4207;
uint64_t a0_t4232 = a0_t4230|a0_t4231;
void *a0_p4233 = (uint8_t*)a0_t4229 + (intptr_t)a0_t4232 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4233;
__builtin_memcpy(&a0_t4233,a0_p4233,sizeof(a0_t4233));
a0_s685 a0_v4234 = a0_t4233;
int32_t a0_t4235 = a0_v4177;
int32_t a0_t4236 = (int32_t)(0ULL);
bool a0_t4237 = a0_t4235==a0_t4236;
if (a0_t4237) {
void *a0_p4239 = (void*)&a0_v4209;
double a0_t4240 = a0_v4209;
a0_s685 a0_t4241 = a0_v4227;
double a0_t4242 = a0_t4241.a0_m688;
a0_s685 a0_t4243 = a0_v4227;
double a0_t4244 = a0_t4243.a0_m688;
double a0_t4245 = a0_t4242*a0_t4244;
double a0_t4246 = a0_t4240+a0_t4245;
a0_s685 a0_t4247 = a0_v4227;
double a0_t4248 = a0_t4247.a0_m689;
a0_s685 a0_t4249 = a0_v4227;
double a0_t4250 = a0_t4249.a0_m689;
double a0_t4251 = a0_t4248*a0_t4250;
double a0_t4252 = a0_t4246+a0_t4251;
a0_s685 a0_t4253 = a0_v4234;
double a0_t4254 = a0_t4253.a0_m688;
a0_s685 a0_t4255 = a0_v4234;
double a0_t4256 = a0_t4255.a0_m688;
double a0_t4257 = a0_t4254*a0_t4256;
double a0_t4258 = a0_t4252-a0_t4257;
a0_s685 a0_t4259 = a0_v4234;
double a0_t4260 = a0_t4259.a0_m689;
a0_s685 a0_t4261 = a0_v4234;
double a0_t4262 = a0_t4261.a0_m689;
double a0_t4263 = a0_t4260*a0_t4262;
double a0_t4264 = a0_t4258-a0_t4263;
__builtin_memcpy(a0_p4239,&a0_t4264,sizeof(a0_t4264));
}
else {
int32_t a0_t4267 = a0_v4177;
int32_t a0_t4268 = (int32_t)(1ULL);
bool a0_t4269 = a0_t4267==a0_t4268;
if (a0_t4269) {
void *a0_p4271 = (void*)&a0_v4209;
double a0_t4272 = a0_v4209;
double a0_t4273 = (double)(2.0);
a0_s685 a0_t4274 = a0_v4227;
double a0_t4275 = a0_t4274.a0_m688;
a0_s685 a0_t4276 = a0_v4234;
double a0_t4277 = a0_t4276.a0_m688;
double a0_t4278 = a0_t4275*a0_t4277;
a0_s685 a0_t4279 = a0_v4227;
double a0_t4280 = a0_t4279.a0_m689;
a0_s685 a0_t4281 = a0_v4234;
double a0_t4282 = a0_t4281.a0_m689;
double a0_t4283 = a0_t4280*a0_t4282;
double a0_t4284 = a0_t4278+a0_t4283;
double a0_t4285 = a0_t4273*a0_t4284;
double a0_t4286 = a0_t4272+a0_t4285;
__builtin_memcpy(a0_p4271,&a0_t4286,sizeof(a0_t4286));
}
else {
{
void *a0_p4290 = (void*)&a0_v4209;
double a0_t4291 = a0_v4209;
double a0_t4292 = (double)(2.0);
a0_s685 a0_t4293 = a0_v4227;
double a0_t4294 = a0_t4293.a0_m688;
a0_s685 a0_t4295 = a0_v4234;
double a0_t4296 = a0_t4295.a0_m689;
double a0_t4297 = a0_t4294*a0_t4296;
a0_s685 a0_t4298 = a0_v4227;
double a0_t4299 = a0_t4298.a0_m689;
a0_s685 a0_t4300 = a0_v4234;
double a0_t4301 = a0_t4300.a0_m688;
double a0_t4302 = a0_t4299*a0_t4301;
double a0_t4303 = a0_t4297-a0_t4302;
double a0_t4304 = a0_t4292*a0_t4303;
double a0_t4305 = a0_t4291+a0_t4304;
__builtin_memcpy(a0_p4290,&a0_t4305,sizeof(a0_t4305));
}
}
}
}
void *a0_p4308 = (void*)&a0_v4211;
uint64_t a0_t4309 = a0_v4211;
uint64_t a0_t4310 = (uint64_t)(1ULL);
uint64_t a0_t4311 = (uint64_t)((uint64_t)a0_t4309+(uint64_t)a0_t4310);
__builtin_memcpy(a0_p4308,&a0_t4311,sizeof(a0_t4311));
}
}
double a0_t4316 = a0_v4209;
a0_s4079 a0_t4315;__builtin_memset(&a0_t4315,0,sizeof(a0_t4315));
a0_t4315.tag=0U;
a0_t4315.payload.v0.a0_m7363=a0_t4316;
return a0_t4315;
}
static a0_s4079 a0_f4318(a0_s2146* a0_v4319,uint64_t a0_v4320,uint32_t a0_v4321,int32_t a0_v4322,uint32_t a0_v4323) {
a0_s2146* a0_t4327 = a0_v4319;
bool a0_t4326 = a0_f3115(a0_t4327);
bool a0_t4328 = !a0_t4326;
bool a0_t4334 = a0_t4328;
if (!a0_t4334) {
uint64_t a0_t4329 = a0_v4320;
a0_s2146* a0_t4330 = a0_v4319;
void *a0_p4331 = (uint8_t*)a0_t4330 + 8ULL;
a0_s2149 a0_t4331;
__builtin_memcpy(&a0_t4331,a0_p4331,sizeof(a0_t4331));
uint64_t a0_t4332 = a0_t4331.a0_m7320;
bool a0_t4333 = a0_t4329>=a0_t4332;
a0_t4334 = a0_t4333;
}
bool a0_t4339 = a0_t4334;
if (!a0_t4339) {
uint32_t a0_t4335 = a0_v4321;
a0_s2146* a0_t4336 = a0_v4319;
void *a0_p4337 = (uint8_t*)a0_t4336 + 0ULL;
uint32_t a0_t4337;
__builtin_memcpy(&a0_t4337,a0_p4337,sizeof(a0_t4337));
bool a0_t4338 = a0_t4335>=a0_t4337;
a0_t4339 = a0_t4338;
}
bool a0_t4343 = a0_t4339;
if (!a0_t4343) {
int32_t a0_t4340 = a0_v4322;
int32_t a0_t4341 = (int32_t)(0ULL);
bool a0_t4342 = a0_t4340<a0_t4341;
a0_t4343 = a0_t4342;
}
bool a0_t4347 = a0_t4343;
if (!a0_t4347) {
int32_t a0_t4344 = a0_v4322;
int32_t a0_t4345 = (int32_t)(2ULL);
bool a0_t4346 = a0_t4344>a0_t4345;
a0_t4347 = a0_t4346;
}
if (a0_t4347) {
int32_t a0_t4351 = a0_c2123;
a0_s4079 a0_t4350;__builtin_memset(&a0_t4350,0,sizeof(a0_t4350));
a0_t4350.tag=1U;
a0_t4350.payload.v1.a0_m7365=a0_t4351;
return a0_t4350;
}
a0_s2146* a0_t4354 = a0_v4319;
void *a0_p4355 = (uint8_t*)a0_t4354 + 8ULL;
a0_s2149 a0_t4355;
__builtin_memcpy(&a0_t4355,a0_p4355,sizeof(a0_t4355));
a0_s2140* a0_t4356 = a0_t4355.a0_m7319;
uint64_t a0_t4357 = a0_v4320;
void *a0_p4358 = (uint8_t*)a0_t4356 + (intptr_t)a0_t4357 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t4358;
__builtin_memcpy(&a0_t4358,a0_p4358,sizeof(a0_t4358));
a0_s2140 a0_v4359 = a0_t4358;
a0_s2140 a0_t4362 = a0_v4359;
int32_t a0_t4363 = a0_t4362.a0_m2142;
bool a0_t4361 = a0_f2871(a0_t4363);
bool a0_t4364 = !a0_t4361;
if (a0_t4364) {
int32_t a0_t4368 = a0_c2123;
a0_s4079 a0_t4367;__builtin_memset(&a0_t4367,0,sizeof(a0_t4367));
a0_t4367.tag=1U;
a0_t4367.payload.v1.a0_m7365=a0_t4368;
return a0_t4367;
}
double a0_t4371 = (double)(1.5707963267948966192);
double a0_v4372 = a0_t4371;
a0_s2151* a0_t4379;
{
a0_s2146* a0_t4375 = a0_v4319;
uint32_t a0_t4376 = a0_v4323;
uint64_t a0_t4377 = a0_v4320;
double a0_t4378 = a0_v4372;
a0_s3179 a0_t4374 = a0_f4019(a0_t4375,a0_t4376,a0_t4377,a0_t4378);
a0_s3179 a0_v7893 = a0_t4374;
a0_s3179 a0_t7902 = a0_v7893;
uint32_t a0_t7899 = a0_t7902.tag;
uint32_t a0_t7900 = (uint32_t)(1ULL);
bool a0_t7901 = a0_t7899==a0_t7900;
if (a0_t7901) {
a0_s3179 a0_t7905 = a0_v7893;
int32_t a0_t7904 = a0_t7905.payload.v1.a0_m7359;
a0_s4079 a0_t7896;__builtin_memset(&a0_t7896,0,sizeof(a0_t7896));
a0_t7896.tag=1U;
a0_t7896.payload.v1.a0_m7365=a0_t7904;
return a0_t7896;
}
a0_s3179 a0_t7907 = a0_v7893;
a0_s2151* a0_t7906 = a0_t7907.payload.v0.a0_m7357;
a0_t4379 = a0_t7906;goto a0_yield4379;
}
a0_yield4379:;
a0_s2151* a0_v4380 = a0_t4379;
a0_s2151* a0_t4383 = a0_v4380;
uint32_t a0_t4384 = a0_v4321;
int32_t a0_t4385 = a0_v4322;
a0_s4079 a0_t4382 = a0_f4174(a0_t4383,a0_t4384,a0_t4385);
a0_s4079 a0_v4386 = a0_t4382;
a0_s2151* a0_t4389 = a0_v4380;
a0_f3156(a0_t4389);
a0_unit a0_t4388 = {};
a0_s2151* a0_t4398;
{
a0_s2146* a0_t4393 = a0_v4319;
uint32_t a0_t4394 = a0_v4323;
uint64_t a0_t4395 = a0_v4320;
double a0_t4396 = a0_v4372;
double a0_t4397 = -a0_t4396;
a0_s3179 a0_t4392 = a0_f4019(a0_t4393,a0_t4394,a0_t4395,a0_t4397);
a0_s3179 a0_v7908 = a0_t4392;
a0_s3179 a0_t7917 = a0_v7908;
uint32_t a0_t7914 = a0_t7917.tag;
uint32_t a0_t7915 = (uint32_t)(1ULL);
bool a0_t7916 = a0_t7914==a0_t7915;
if (a0_t7916) {
a0_s3179 a0_t7920 = a0_v7908;
int32_t a0_t7919 = a0_t7920.payload.v1.a0_m7359;
a0_s4079 a0_t7911;__builtin_memset(&a0_t7911,0,sizeof(a0_t7911));
a0_t7911.tag=1U;
a0_t7911.payload.v1.a0_m7365=a0_t7919;
return a0_t7911;
}
a0_s3179 a0_t7922 = a0_v7908;
a0_s2151* a0_t7921 = a0_t7922.payload.v0.a0_m7357;
a0_t4398 = a0_t7921;goto a0_yield4398;
}
a0_yield4398:;
a0_s2151* a0_v4399 = a0_t4398;
a0_s2151* a0_t4402 = a0_v4399;
uint32_t a0_t4403 = a0_v4321;
int32_t a0_t4404 = a0_v4322;
a0_s4079 a0_t4401 = a0_f4174(a0_t4402,a0_t4403,a0_t4404);
a0_s4079 a0_v4405 = a0_t4401;
a0_s2151* a0_t4408 = a0_v4399;
a0_f3156(a0_t4408);
a0_unit a0_t4407 = {};
double a0_t4413;
{
a0_s4079 a0_t4412 = a0_v4386;
a0_s4079 a0_v7923 = a0_t4412;
a0_s4079 a0_t7932 = a0_v7923;
uint32_t a0_t7929 = a0_t7932.tag;
uint32_t a0_t7930 = (uint32_t)(1ULL);
bool a0_t7931 = a0_t7929==a0_t7930;
if (a0_t7931) {
a0_s4079 a0_t7935 = a0_v7923;
int32_t a0_t7934 = a0_t7935.payload.v1.a0_m7365;
a0_s4079 a0_t7926;__builtin_memset(&a0_t7926,0,sizeof(a0_t7926));
a0_t7926.tag=1U;
a0_t7926.payload.v1.a0_m7365=a0_t7934;
return a0_t7926;
}
a0_s4079 a0_t7937 = a0_v7923;
double a0_t7936 = a0_t7937.payload.v0.a0_m7363;
a0_t4413 = a0_t7936;goto a0_yield4413;
}
a0_yield4413:;
double a0_t4415;
{
a0_s4079 a0_t4414 = a0_v4405;
a0_s4079 a0_v7938 = a0_t4414;
a0_s4079 a0_t7947 = a0_v7938;
uint32_t a0_t7944 = a0_t7947.tag;
uint32_t a0_t7945 = (uint32_t)(1ULL);
bool a0_t7946 = a0_t7944==a0_t7945;
if (a0_t7946) {
a0_s4079 a0_t7950 = a0_v7938;
int32_t a0_t7949 = a0_t7950.payload.v1.a0_m7365;
a0_s4079 a0_t7941;__builtin_memset(&a0_t7941,0,sizeof(a0_t7941));
a0_t7941.tag=1U;
a0_t7941.payload.v1.a0_m7365=a0_t7949;
return a0_t7941;
}
a0_s4079 a0_t7952 = a0_v7938;
double a0_t7951 = a0_t7952.payload.v0.a0_m7363;
a0_t4415 = a0_t7951;goto a0_yield4415;
}
a0_yield4415:;
double a0_t4416 = a0_t4413-a0_t4415;
double a0_t4417 = (double)(2.0);
double a0_t4418 = a0_t4416/a0_t4417;
a0_s4079 a0_t4411;__builtin_memset(&a0_t4411,0,sizeof(a0_t4411));
a0_t4411.tag=0U;
a0_t4411.payload.v0.a0_m7363=a0_t4418;
return a0_t4411;
}
static a0_s2805 a0_f4420(a0_s2146* a0_v4421,uint64_t a0_v4422,double a0_v4423) {
a0_s2146* a0_t4427 = a0_v4421;
bool a0_t4426 = a0_f3115(a0_t4427);
bool a0_t4428 = !a0_t4426;
bool a0_t4434 = a0_t4428;
if (!a0_t4434) {
uint64_t a0_t4429 = a0_v4422;
a0_s2146* a0_t4430 = a0_v4421;
void *a0_p4431 = (uint8_t*)a0_t4430 + 8ULL;
a0_s2149 a0_t4431;
__builtin_memcpy(&a0_t4431,a0_p4431,sizeof(a0_t4431));
uint64_t a0_t4432 = a0_t4431.a0_m7320;
bool a0_t4433 = a0_t4429>=a0_t4432;
a0_t4434 = a0_t4433;
}
bool a0_t4444 = a0_t4434;
if (!a0_t4444) {
a0_s2146* a0_t4437 = a0_v4421;
void *a0_p4438 = (uint8_t*)a0_t4437 + 8ULL;
a0_s2149 a0_t4438;
__builtin_memcpy(&a0_t4438,a0_p4438,sizeof(a0_t4438));
a0_s2140* a0_t4439 = a0_t4438.a0_m7319;
uint64_t a0_t4440 = a0_v4422;
void *a0_p4441 = (uint8_t*)a0_t4439 + (intptr_t)a0_t4440 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t4441;
__builtin_memcpy(&a0_t4441,a0_p4441,sizeof(a0_t4441));
int32_t a0_t4442 = a0_t4441.a0_m2142;
bool a0_t4436 = a0_f2871(a0_t4442);
bool a0_t4443 = !a0_t4436;
a0_t4444 = a0_t4443;
}
bool a0_t4449 = a0_t4444;
if (!a0_t4449) {
double a0_t4447 = a0_v4423;
bool a0_t4446 = a0_f2882(a0_t4447);
bool a0_t4448 = !a0_t4446;
a0_t4449 = a0_t4448;
}
if (a0_t4449) {
int32_t a0_t4453 = a0_c2123;
a0_s2805 a0_t4452;__builtin_memset(&a0_t4452,0,sizeof(a0_t4452));
a0_t4452.tag=1U;
a0_t4452.payload.v1.a0_m7355=a0_t4453;
return a0_t4452;
}
a0_s2146* a0_t4460;
{
a0_s2146* a0_t4458 = a0_v4421;
void *a0_p4459 = (uint8_t*)a0_t4458 + 0ULL;
uint32_t a0_t4459;
__builtin_memcpy(&a0_t4459,a0_p4459,sizeof(a0_t4459));
a0_s2805 a0_t4457 = a0_f2803(a0_t4459);
a0_s2805 a0_v7953 = a0_t4457;
a0_s2805 a0_t7962 = a0_v7953;
uint32_t a0_t7959 = a0_t7962.tag;
uint32_t a0_t7960 = (uint32_t)(1ULL);
bool a0_t7961 = a0_t7959==a0_t7960;
if (a0_t7961) {
a0_s2805 a0_t7965 = a0_v7953;
int32_t a0_t7964 = a0_t7965.payload.v1.a0_m7355;
a0_s2805 a0_t7956;__builtin_memset(&a0_t7956,0,sizeof(a0_t7956));
a0_t7956.tag=1U;
a0_t7956.payload.v1.a0_m7355=a0_t7964;
return a0_t7956;
}
a0_s2805 a0_t7967 = a0_v7953;
a0_s2146* a0_t7966 = a0_t7967.payload.v0.a0_m7353;
a0_t4460 = a0_t7966;goto a0_yield4460;
}
a0_yield4460:;
a0_s2146* a0_v4461 = a0_t4460;
uint64_t a0_t4462 = (uint64_t)(0ULL);
uint64_t a0_v4463 = a0_t4462;
while (true) {
uint64_t a0_t4464 = a0_v4463;
a0_s2146* a0_t4465 = a0_v4421;
void *a0_p4466 = (uint8_t*)a0_t4465 + 8ULL;
a0_s2149 a0_t4466;
__builtin_memcpy(&a0_t4466,a0_p4466,sizeof(a0_t4466));
uint64_t a0_t4467 = a0_t4466.a0_m7320;
bool a0_t4468 = a0_t4464<a0_t4467;
if (!a0_t4468) break;
{
a0_s2146* a0_t4470 = a0_v4421;
void *a0_p4471 = (uint8_t*)a0_t4470 + 8ULL;
a0_s2149 a0_t4471;
__builtin_memcpy(&a0_t4471,a0_p4471,sizeof(a0_t4471));
a0_s2140* a0_t4472 = a0_t4471.a0_m7319;
uint64_t a0_t4473 = a0_v4463;
void *a0_p4474 = (uint8_t*)a0_t4472 + (intptr_t)a0_t4473 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t4474;
__builtin_memcpy(&a0_t4474,a0_p4474,sizeof(a0_t4474));
a0_s2140 a0_v4475 = a0_t4474;
a0_s2146* a0_t4478 = a0_v4461;
a0_s2140 a0_t4479 = a0_v4475;
int32_t a0_t4480 = a0_t4479.a0_m2142;
a0_s2140 a0_t4481 = a0_v4475;
uint32_t a0_t4482 = a0_t4481.a0_m2143;
a0_s2140 a0_t4483 = a0_v4475;
uint32_t a0_t4484 = a0_t4483.a0_m2144;
a0_s2140 a0_t4485 = a0_v4475;
double a0_t4486 = a0_t4485.a0_m2145;
int32_t a0_t4477 = a0_f3009(a0_t4478,a0_t4480,a0_t4482,a0_t4484,a0_t4486);
int32_t a0_v4487 = a0_t4477;
int32_t a0_t4488 = a0_v4487;
int32_t a0_t4489 = (int32_t)(0ULL);
bool a0_t4490 = a0_t4488==a0_t4489;
bool a0_t4494 = a0_t4490;
if (a0_t4494) {
uint64_t a0_t4491 = a0_v4422;
uint64_t a0_t4492 = a0_v4463;
bool a0_t4493 = a0_t4491==a0_t4492;
a0_t4494 = a0_t4493;
}
if (a0_t4494) {
void *a0_p4496 = (void*)&a0_v4487;
a0_s2146* a0_t4499 = a0_v4461;
a0_s2140 a0_t4500 = a0_v4475;
int32_t a0_t4501 = a0_t4500.a0_m2142;
a0_s2140 a0_t4502 = a0_v4475;
uint32_t a0_t4503 = a0_t4502.a0_m2143;
a0_s2140 a0_t4504 = a0_v4475;
uint32_t a0_t4505 = a0_t4504.a0_m2144;
double a0_t4506 = a0_v4423;
int32_t a0_t4498 = a0_f3009(a0_t4499,a0_t4501,a0_t4503,a0_t4505,a0_t4506);
__builtin_memcpy(a0_p4496,&a0_t4498,sizeof(a0_t4498));
}
int32_t a0_t4509 = a0_v4487;
int32_t a0_t4510 = (int32_t)(0ULL);
bool a0_t4511 = a0_t4509!=a0_t4510;
if (a0_t4511) {
a0_s2146* a0_t4515 = a0_v4461;
a0_f2849(a0_t4515);
a0_unit a0_t4514 = {};
int32_t a0_t4519 = a0_v4487;
a0_s2805 a0_t4518;__builtin_memset(&a0_t4518,0,sizeof(a0_t4518));
a0_t4518.tag=1U;
a0_t4518.payload.v1.a0_m7355=a0_t4519;
return a0_t4518;
}
void *a0_p4522 = (void*)&a0_v4463;
uint64_t a0_t4522;
__builtin_memcpy(&a0_t4522,a0_p4522,sizeof(a0_t4522));
uint64_t a0_t4523 = (uint64_t)(1ULL);
uint64_t a0_t4524 = (uint64_t)((uint64_t)a0_t4522+(uint64_t)a0_t4523);
__builtin_memcpy(a0_p4522,&a0_t4524,sizeof(a0_t4524));
}
}
a0_s2146* a0_t4528 = a0_v4461;
a0_s2805 a0_t4527;__builtin_memset(&a0_t4527,0,sizeof(a0_t4527));
a0_t4527.tag=0U;
a0_t4527.payload.v0.a0_m7353=a0_t4528;
return a0_t4527;
}
static uint64_t a0_f147(uint64_t a0_v148,uint64_t a0_v149) {
uint64_t a0_t151 = a0_v148;
uint64_t a0_t152 = (uint64_t)(0ULL);
bool a0_t153 = a0_t151==a0_t152;
if (a0_t153) {
uint64_t a0_t155 = (uint64_t)(9223372036854775807ULL);
return a0_t155;
}
int64_t a0_t158 = (int64_t)(1ULL);
int64_t a0_t159 = (int64_t)(0ULL-(uint64_t)a0_t158);
int64_t a0_t161 = (int64_t)a0_t159;
uint64_t a0_t162 = (uint64_t)a0_t161;
uint64_t a0_t163 = (uint64_t)(1ULL);
uint64_t a0_t164 = a0_t162 >> ((uint64_t)a0_t163 & 63);
uint64_t a0_t165 = (uint64_t)a0_t164;
uint64_t a0_v166 = a0_t165;
uint64_t a0_t167 = a0_v149;
uint64_t a0_t168 = (uint64_t)_Alignof(uint64_t);
uint64_t a0_t169 = (uint64_t)a0_t168;
bool a0_t170 = a0_t167>a0_t169;
if (a0_t170) {
uint64_t a0_t172 = (uint64_t)sizeof(void*);
uint64_t a0_t173 = (uint64_t)a0_t172;
uint64_t a0_v174 = a0_t173;
uint64_t a0_t175 = a0_v149;
uint64_t a0_t176 = a0_v166;
uint64_t a0_t177 = a0_v174;
uint64_t a0_t178 = (uint64_t)((uint64_t)a0_t176-(uint64_t)a0_t177);
bool a0_t179 = a0_t175>a0_t178;
if (a0_t179) {
uint64_t a0_t181 = (uint64_t)(0ULL);
return a0_t181;
}
uint64_t a0_t184 = a0_v166;
uint64_t a0_t185 = a0_v174;
uint64_t a0_t186 = a0_v149;
uint64_t a0_t187 = (uint64_t)((uint64_t)a0_t185+(uint64_t)a0_t186);
uint64_t a0_t188 = (uint64_t)(1ULL);
uint64_t a0_t189 = (uint64_t)((uint64_t)a0_t187-(uint64_t)a0_t188);
uint64_t a0_t190 = (uint64_t)((uint64_t)a0_t184-(uint64_t)a0_t189);
uint64_t a0_t191 = a0_v148;
uint64_t a0_t192 = (uint64_t)a0_udiv(a0_t190,a0_t191,64,0);
return a0_t192;
}
uint64_t a0_t195 = a0_v166;
uint64_t a0_t196 = a0_v148;
uint64_t a0_t197 = (uint64_t)a0_udiv(a0_t195,a0_t196,64,0);
return a0_t197;
}
static a0_s685 a0_f690(double a0_v691,double a0_v692) {
double a0_t696 = a0_v691;
double a0_t698 = a0_v692;
a0_s685 a0_t694;
a0_t694.a0_m688 = a0_t696;
a0_t694.a0_m689 = a0_t698;
return a0_t694;
}
static a0_s685 a0_f700(a0_s685 a0_v701,a0_s685 a0_v702) {
a0_s685 a0_t706 = a0_v701;
double a0_t707 = a0_t706.a0_m688;
a0_s685 a0_t708 = a0_v702;
double a0_t709 = a0_t708.a0_m688;
double a0_t710 = a0_t707*a0_t709;
a0_s685 a0_t711 = a0_v701;
double a0_t712 = a0_t711.a0_m689;
a0_s685 a0_t713 = a0_v702;
double a0_t714 = a0_t713.a0_m689;
double a0_t715 = a0_t712*a0_t714;
double a0_t716 = a0_t710-a0_t715;
a0_s685 a0_t717 = a0_v701;
double a0_t718 = a0_t717.a0_m688;
a0_s685 a0_t719 = a0_v702;
double a0_t720 = a0_t719.a0_m689;
double a0_t721 = a0_t718*a0_t720;
a0_s685 a0_t722 = a0_v701;
double a0_t723 = a0_t722.a0_m689;
a0_s685 a0_t724 = a0_v702;
double a0_t725 = a0_t724.a0_m688;
double a0_t726 = a0_t723*a0_t725;
double a0_t727 = a0_t721+a0_t726;
a0_s685 a0_t705 = a0_f690(a0_t716,a0_t727);
return a0_t705;
}
static a0_s685 a0_f729(a0_s685 a0_v730,a0_s685 a0_v731) {
a0_s685 a0_t735 = a0_v730;
double a0_t736 = a0_t735.a0_m688;
a0_s685 a0_t737 = a0_v731;
double a0_t738 = a0_t737.a0_m688;
double a0_t739 = a0_t736+a0_t738;
a0_s685 a0_t740 = a0_v730;
double a0_t741 = a0_t740.a0_m689;
a0_s685 a0_t742 = a0_v731;
double a0_t743 = a0_t742.a0_m689;
double a0_t744 = a0_t741+a0_t743;
a0_s685 a0_t734 = a0_f690(a0_t739,a0_t744);
return a0_t734;
}
static a0_s685 a0_f746(a0_s685 a0_v747) {
a0_s685 a0_t751 = a0_v747;
double a0_t752 = a0_t751.a0_m688;
a0_s685 a0_t753 = a0_v747;
double a0_t754 = a0_t753.a0_m689;
double a0_t755 = -a0_t754;
a0_s685 a0_t750 = a0_f690(a0_t752,a0_t755);
return a0_t750;
}
static a0_s685 a0_f757(a0_s685 a0_v758,double a0_v759) {
a0_s685 a0_t763 = a0_v758;
double a0_t764 = a0_t763.a0_m688;
double a0_t765 = a0_v759;
double a0_t766 = a0_t764*a0_t765;
a0_s685 a0_t767 = a0_v758;
double a0_t768 = a0_t767.a0_m689;
double a0_t769 = a0_v759;
double a0_t770 = a0_t768*a0_t769;
a0_s685 a0_t762 = a0_f690(a0_t766,a0_t770);
return a0_t762;
}
static a0_s685 a0_f772(a0_s685 a0_v773,a0_s685 a0_v774) {
a0_s685 a0_t778 = a0_v773;
double a0_t779 = a0_t778.a0_m688;
a0_s685 a0_t780 = a0_v774;
double a0_t781 = a0_t780.a0_m688;
double a0_t782 = a0_t779-a0_t781;
a0_s685 a0_t783 = a0_v773;
double a0_t784 = a0_t783.a0_m689;
a0_s685 a0_t785 = a0_v774;
double a0_t786 = a0_t785.a0_m689;
double a0_t787 = a0_t784-a0_t786;
a0_s685 a0_t777 = a0_f690(a0_t782,a0_t787);
return a0_t777;
}
static double a0_f789(a0_s685 a0_v790) {
a0_s685 a0_t792 = a0_v790;
double a0_t793 = a0_t792.a0_m688;
a0_s685 a0_t794 = a0_v790;
double a0_t795 = a0_t794.a0_m688;
double a0_t796 = a0_t793*a0_t795;
a0_s685 a0_t797 = a0_v790;
double a0_t798 = a0_t797.a0_m689;
a0_s685 a0_t799 = a0_v790;
double a0_t800 = a0_t799.a0_m689;
double a0_t801 = a0_t798*a0_t800;
double a0_t802 = a0_t796+a0_t801;
return a0_t802;
}
static a0_s685 a0_f804(uint32_t a0_v806) {
uint32_t a0_t808 = a0_v806;
uint32_t a0_t809 = (uint32_t)(3ULL);
uint32_t a0_t810 = a0_t808&a0_t809;
uint32_t a0_v811 = a0_t810;
uint32_t a0_t812 = a0_v811;
uint32_t a0_t813 = (uint32_t)(0ULL);
bool a0_t814 = a0_t812==a0_t813;
if (a0_t814) {
double a0_t818 = (double)(1.0);
double a0_t819 = (double)(0.0);
a0_s685 a0_t817 = a0_f690(a0_t818,a0_t819);
return a0_t817;
}
uint32_t a0_t822 = a0_v811;
uint32_t a0_t823 = (uint32_t)(1ULL);
bool a0_t824 = a0_t822==a0_t823;
if (a0_t824) {
double a0_t828 = (double)(0.0);
double a0_t829 = (double)(1.0);
a0_s685 a0_t827 = a0_f690(a0_t828,a0_t829);
return a0_t827;
}
uint32_t a0_t832 = a0_v811;
uint32_t a0_t833 = (uint32_t)(2ULL);
bool a0_t834 = a0_t832==a0_t833;
if (a0_t834) {
double a0_t838 = (double)(1.0);
double a0_t839 = -a0_t838;
double a0_t840 = (double)(0.0);
a0_s685 a0_t837 = a0_f690(a0_t839,a0_t840);
return a0_t837;
}
double a0_t845 = (double)(0.0);
double a0_t846 = (double)(1.0);
double a0_t847 = -a0_t846;
a0_s685 a0_t844 = a0_f690(a0_t845,a0_t847);
return a0_t844;
}
static a0_s685 a0_f849(a0_s685 a0_v850,a0_s685 a0_v851,a0_s685 a0_v852,a0_s685 a0_v853) {
a0_s685 a0_t859 = a0_v850;
a0_s685 a0_t860 = a0_v851;
a0_s685 a0_t858 = a0_f700(a0_t859,a0_t860);
a0_s685 a0_t863 = a0_v852;
a0_s685 a0_t864 = a0_v853;
a0_s685 a0_t862 = a0_f700(a0_t863,a0_t864);
a0_s685 a0_t856 = a0_f729(a0_t858,a0_t862);
return a0_t856;
}
static bool a0_f866(a0_s685 a0_v867) {
a0_s685 a0_t869 = a0_v867;
double a0_t870 = a0_t869.a0_m688;
double a0_t871 = (double)(1.7976931348623157e308);
double a0_t872 = -a0_t871;
bool a0_t873 = a0_t870>=a0_t872;
bool a0_t878 = a0_t873;
if (a0_t878) {
a0_s685 a0_t874 = a0_v867;
double a0_t875 = a0_t874.a0_m688;
double a0_t876 = (double)(1.7976931348623157e308);
bool a0_t877 = a0_t875<=a0_t876;
a0_t878 = a0_t877;
}
bool a0_t884 = a0_t878;
if (a0_t884) {
a0_s685 a0_t879 = a0_v867;
double a0_t880 = a0_t879.a0_m689;
double a0_t881 = (double)(1.7976931348623157e308);
double a0_t882 = -a0_t881;
bool a0_t883 = a0_t880>=a0_t882;
a0_t884 = a0_t883;
}
bool a0_t889 = a0_t884;
if (a0_t889) {
a0_s685 a0_t885 = a0_v867;
double a0_t886 = a0_t885.a0_m689;
double a0_t887 = (double)(1.7976931348623157e308);
bool a0_t888 = a0_t886<=a0_t887;
a0_t889 = a0_t888;
}
return a0_t889;
}
static a0_s907 a0_f898(uint32_t a0_v899,uint32_t* a0_v901,uint32_t a0_v902,double* a0_v904,uint64_t a0_v905) {
uint32_t a0_t909 = a0_v899;
uint32_t a0_t910 = (uint32_t)(0ULL);
bool a0_t911 = a0_t909==a0_t910;
bool a0_t915 = a0_t911;
if (!a0_t915) {
uint32_t a0_t912 = a0_v899;
uint32_t a0_t913 = (uint32_t)(62ULL);
bool a0_t914 = a0_t912>a0_t913;
a0_t915 = a0_t914;
}
bool a0_t919 = a0_t915;
if (!a0_t919) {
uint32_t a0_t916 = a0_v902;
uint32_t a0_t917 = a0_v899;
bool a0_t918 = a0_t916>a0_t917;
a0_t919 = a0_t918;
}
bool a0_t924 = a0_t919;
if (!a0_t924) {
double* a0_t920 = a0_v904;
uint64_t a0_t921 = (uint64_t)(0ULL);
double* a0_t922 = (double*)(uintptr_t)a0_t921;
bool a0_t923 = a0_t920==a0_t922;
a0_t924 = a0_t923;
}
bool a0_t933 = a0_t924;
if (!a0_t933) {
uint32_t a0_t925 = a0_v902;
uint32_t a0_t926 = (uint32_t)(0ULL);
bool a0_t927 = a0_t925!=a0_t926;
bool a0_t932 = a0_t927;
if (a0_t932) {
uint32_t* a0_t928 = a0_v901;
uint64_t a0_t929 = (uint64_t)(0ULL);
uint32_t* a0_t930 = (uint32_t*)(uintptr_t)a0_t929;
bool a0_t931 = a0_t928==a0_t930;
a0_t932 = a0_t931;
}
a0_t933 = a0_t932;
}
if (a0_t933) {
int32_t a0_t937 = (int32_t)(1ULL);
a0_s907 a0_t936;__builtin_memset(&a0_t936,0,sizeof(a0_t936));
a0_t936.tag=1U;
a0_t936.payload.v1.a0_m7369=a0_t937;
return a0_t936;
}
uint64_t a0_t940 = (uint64_t)(1ULL);
uint64_t a0_t941 = (uint64_t)a0_t940;
uint32_t a0_t942 = a0_v902;
uint64_t a0_t943 = (uint64_t)a0_t942;
uint64_t a0_t944 = (uint64_t)((uint64_t)a0_t941<<((uint64_t)a0_t943 & 63));
uint64_t a0_v945 = a0_t944;
uint64_t a0_t946 = a0_v905;
uint64_t a0_t947 = a0_v945;
bool a0_t948 = a0_t946!=a0_t947;
if (a0_t948) {
int32_t a0_t952 = (int32_t)(1ULL);
a0_s907 a0_t951;__builtin_memset(&a0_t951,0,sizeof(a0_t951));
a0_t951.tag=1U;
a0_t951.payload.v1.a0_m7369=a0_t952;
return a0_t951;
}
uint64_t a0_t958 = (uint64_t)(0ULL);
a0_a7327 a0_t957;
for(uint64_t a0_i957=0;a0_i957<63ULL;a0_i957++){a0_t957.data[a0_i957]=a0_t958;}
uint32_t a0_t961 = a0_v902;
a0_s892 a0_t955;
a0_t955.a0_m896 = a0_t957;
a0_t955.a0_m897 = a0_t961;
a0_s892 a0_v962 = a0_t955;
uint64_t a0_t963 = (uint64_t)(0ULL);
uint64_t a0_v964 = a0_t963;
uint32_t a0_t965 = (uint32_t)(0ULL);
uint32_t a0_v966 = a0_t965;
while (true) {
uint32_t a0_t967 = a0_v966;
uint32_t a0_t968 = a0_v902;
bool a0_t969 = a0_t967<a0_t968;
if (!a0_t969) break;
{
uint32_t* a0_t971 = a0_v901;
uint32_t a0_t972 = a0_v966;
void *a0_p973 = (uint8_t*)a0_t971 + (intptr_t)a0_t972 * (intptr_t)sizeof(uint32_t);
uint32_t a0_t973;
__builtin_memcpy(&a0_t973,a0_p973,sizeof(a0_t973));
uint32_t a0_v974 = a0_t973;
uint32_t a0_t975 = a0_v974;
uint32_t a0_t976 = a0_v899;
bool a0_t977 = a0_t975>=a0_t976;
if (a0_t977) {
int32_t a0_t981 = (int32_t)(1ULL);
a0_s907 a0_t980;__builtin_memset(&a0_t980,0,sizeof(a0_t980));
a0_t980.tag=1U;
a0_t980.payload.v1.a0_m7369=a0_t981;
return a0_t980;
}
uint64_t a0_t984 = (uint64_t)(1ULL);
uint64_t a0_t985 = (uint64_t)a0_t984;
uint32_t a0_t986 = a0_v974;
uint64_t a0_t987 = (uint64_t)a0_t986;
uint64_t a0_t988 = (uint64_t)((uint64_t)a0_t985<<((uint64_t)a0_t987 & 63));
uint64_t a0_v989 = a0_t988;
uint64_t a0_t990 = a0_v964;
uint64_t a0_t991 = a0_v989;
uint64_t a0_t992 = a0_t990&a0_t991;
uint64_t a0_t993 = (uint64_t)(0ULL);
bool a0_t994 = a0_t992!=a0_t993;
if (a0_t994) {
int32_t a0_t998 = (int32_t)(1ULL);
a0_s907 a0_t997;__builtin_memset(&a0_t997,0,sizeof(a0_t997));
a0_t997.tag=1U;
a0_t997.payload.v1.a0_m7369=a0_t998;
return a0_t997;
}
void *a0_p1001 = (void*)&a0_v962;
void *a0_p1002 = (uint8_t*)a0_p1001 + 0ULL;
uint32_t a0_t1003 = a0_v966;
if((uint64_t)a0_t1003>=63ULL)__builtin_trap();
void *a0_p1004 = (uint8_t*)a0_p1002 + (intptr_t)a0_t1003 * (intptr_t)sizeof(uint64_t);
uint64_t a0_t1005 = a0_v989;
__builtin_memcpy(a0_p1004,&a0_t1005,sizeof(a0_t1005));
void *a0_p1007 = (void*)&a0_v964;
uint64_t a0_t1008 = a0_v964;
uint64_t a0_t1009 = a0_v989;
uint64_t a0_t1010 = a0_t1008|a0_t1009;
__builtin_memcpy(a0_p1007,&a0_t1010,sizeof(a0_t1010));
void *a0_p1012 = (void*)&a0_v966;
uint32_t a0_t1012;
__builtin_memcpy(&a0_t1012,a0_p1012,sizeof(a0_t1012));
uint32_t a0_t1013 = (uint32_t)(1ULL);
uint32_t a0_t1014 = (uint32_t)((uint64_t)a0_t1012+(uint64_t)a0_t1013);
__builtin_memcpy(a0_p1012,&a0_t1014,sizeof(a0_t1014));
}
}
uint64_t a0_t1016 = (uint64_t)(0ULL);
uint64_t a0_v1017 = a0_t1016;
while (true) {
uint64_t a0_t1018 = a0_v1017;
uint64_t a0_t1019 = a0_v945;
bool a0_t1020 = a0_t1018<a0_t1019;
if (!a0_t1020) break;
{
double* a0_t1022 = a0_v904;
uint64_t a0_t1023 = a0_v1017;
void *a0_p1024 = (uint8_t*)a0_t1022 + (intptr_t)a0_t1023 * (intptr_t)sizeof(double);
double a0_t1025 = (double)(0.0);
__builtin_memcpy(a0_p1024,&a0_t1025,sizeof(a0_t1025));
void *a0_p1027 = (void*)&a0_v1017;
uint64_t a0_t1027;
__builtin_memcpy(&a0_t1027,a0_p1027,sizeof(a0_t1027));
uint64_t a0_t1028 = (uint64_t)(1ULL);
uint64_t a0_t1029 = (uint64_t)((uint64_t)a0_t1027+(uint64_t)a0_t1028);
__builtin_memcpy(a0_p1027,&a0_t1029,sizeof(a0_t1029));
}
}
a0_s892 a0_t1033 = a0_v962;
a0_s907 a0_t1032;__builtin_memset(&a0_t1032,0,sizeof(a0_t1032));
a0_t1032.tag=0U;
a0_t1032.payload.v0.a0_m7367=a0_t1033;
return a0_t1032;
}
static void a0_f1035(a0_s892* a0_v1037,uint64_t a0_v1038,double a0_v1039,double a0_v1040,double* a0_v1041) {
uint64_t a0_t1043 = (uint64_t)(0ULL);
uint64_t a0_v1044 = a0_t1043;
uint32_t a0_t1045 = (uint32_t)(0ULL);
uint32_t a0_v1046 = a0_t1045;
while (true) {
uint32_t a0_t1047 = a0_v1046;
a0_s892* a0_t1048 = a0_v1037;
void *a0_p1049 = (uint8_t*)a0_t1048 + 504ULL;
uint32_t a0_t1049;
__builtin_memcpy(&a0_t1049,a0_p1049,sizeof(a0_t1049));
bool a0_t1050 = a0_t1047<a0_t1049;
if (!a0_t1050) break;
{
uint64_t a0_t1052 = a0_v1038;
a0_s892* a0_t1053 = a0_v1037;
void *a0_p1054 = (uint8_t*)a0_t1053 + 0ULL;
uint32_t a0_t1055 = a0_v1046;
if((uint64_t)a0_t1055>=63ULL)__builtin_trap();
void *a0_p1056 = (uint8_t*)a0_p1054 + (intptr_t)a0_t1055 * (intptr_t)sizeof(uint64_t);
uint64_t a0_t1056;
__builtin_memcpy(&a0_t1056,a0_p1056,sizeof(a0_t1056));
uint64_t a0_t1057 = a0_t1052&a0_t1056;
uint64_t a0_t1058 = (uint64_t)(0ULL);
bool a0_t1059 = a0_t1057!=a0_t1058;
if (a0_t1059) {
void *a0_p1061 = (void*)&a0_v1044;
uint64_t a0_t1062 = a0_v1044;
uint64_t a0_t1063 = (uint64_t)(1ULL);
uint64_t a0_t1064 = (uint64_t)a0_t1063;
uint32_t a0_t1065 = a0_v1046;
uint64_t a0_t1066 = (uint64_t)a0_t1065;
uint64_t a0_t1067 = (uint64_t)((uint64_t)a0_t1064<<((uint64_t)a0_t1066 & 63));
uint64_t a0_t1068 = a0_t1062|a0_t1067;
__builtin_memcpy(a0_p1061,&a0_t1068,sizeof(a0_t1068));
}
void *a0_p1071 = (void*)&a0_v1046;
uint32_t a0_t1071;
__builtin_memcpy(&a0_t1071,a0_p1071,sizeof(a0_t1071));
uint32_t a0_t1072 = (uint32_t)(1ULL);
uint32_t a0_t1073 = (uint32_t)((uint64_t)a0_t1071+(uint64_t)a0_t1072);
__builtin_memcpy(a0_p1071,&a0_t1073,sizeof(a0_t1073));
}
}
double* a0_t1075 = a0_v1041;
uint64_t a0_t1076 = a0_v1044;
void *a0_p1077 = (uint8_t*)a0_t1075 + (intptr_t)a0_t1076 * (intptr_t)sizeof(double);
double a0_t1077;
__builtin_memcpy(&a0_t1077,a0_p1077,sizeof(a0_t1077));
double a0_t1078 = a0_v1039;
double a0_t1079 = a0_v1039;
double a0_t1080 = a0_t1078*a0_t1079;
double a0_t1081 = a0_v1040;
double a0_t1082 = a0_v1040;
double a0_t1083 = a0_t1081*a0_t1082;
double a0_t1084 = a0_t1080+a0_t1083;
double a0_t1085 = a0_t1077+a0_t1084;
__builtin_memcpy(a0_p1077,&a0_t1085,sizeof(a0_t1085));
}
static uint64_t a0_f1106(void) {
int64_t a0_t1108 = (int64_t)(1ULL);
int64_t a0_t1109 = (int64_t)(0ULL-(uint64_t)a0_t1108);
int64_t a0_t1110 = (int64_t)a0_t1109;
uint64_t a0_t1111 = (uint64_t)a0_t1110;
uint64_t a0_t1112 = (uint64_t)(1ULL);
uint64_t a0_t1113 = a0_t1111 >> ((uint64_t)a0_t1112 & 63);
uint64_t a0_t1114 = (uint64_t)a0_t1113;
return a0_t1114;
}
static bool a0_f1116(uint64_t a0_v1117) {
uint64_t a0_t1119 = a0_v1117;
uint64_t a0_t1120 = (uint64_t)(0ULL);
bool a0_t1121 = a0_t1119!=a0_t1120;
bool a0_t1126 = a0_t1121;
if (a0_t1126) {
uint64_t a0_t1122 = a0_v1117;
uint64_t a0_t1124 = a0_f1106();
bool a0_t1125 = a0_t1122<=a0_t1124;
a0_t1126 = a0_t1125;
}
bool a0_t1134 = a0_t1126;
if (a0_t1134) {
uint64_t a0_t1127 = a0_v1117;
uint64_t a0_t1128 = a0_v1117;
uint64_t a0_t1129 = (uint64_t)(1ULL);
uint64_t a0_t1130 = (uint64_t)((uint64_t)a0_t1128-(uint64_t)a0_t1129);
uint64_t a0_t1131 = a0_t1127&a0_t1130;
uint64_t a0_t1132 = (uint64_t)(0ULL);
bool a0_t1133 = a0_t1131==a0_t1132;
a0_t1134 = a0_t1133;
}
return a0_t1134;
}
static void* a0_f1136(uint64_t a0_v1137) {
uint64_t a0_t1139 = a0_v1137;
uint64_t a0_t1141 = a0_f1106();
bool a0_t1142 = a0_t1139>a0_t1141;
if (a0_t1142) {
uint64_t a0_t1144 = (uint64_t)(0ULL);
void* a0_t1145 = (void*)(uintptr_t)a0_t1144;
return a0_t1145;
}
uint64_t a0_t1150 = a0_v1137;
uint64_t a0_t1151 = (uint64_t)a0_t1150;
void* a0_t1149 = malloc(a0_t1151);
return a0_t1149;
}
static void* a0_f1153(uint64_t a0_v1154,uint64_t a0_v1155) {
uint64_t a0_t1157 = a0_v1154;
uint64_t a0_t1159 = a0_f1106();
bool a0_t1160 = a0_t1157>a0_t1159;
bool a0_t1165 = a0_t1160;
if (!a0_t1165) {
uint64_t a0_t1161 = a0_v1155;
uint64_t a0_t1163 = a0_f1106();
bool a0_t1164 = a0_t1161>a0_t1163;
a0_t1165 = a0_t1164;
}
bool a0_t1176 = a0_t1165;
if (!a0_t1176) {
uint64_t a0_t1166 = a0_v1155;
uint64_t a0_t1167 = (uint64_t)(0ULL);
bool a0_t1168 = a0_t1166!=a0_t1167;
bool a0_t1175 = a0_t1168;
if (a0_t1175) {
uint64_t a0_t1169 = a0_v1154;
uint64_t a0_t1171 = a0_f1106();
uint64_t a0_t1172 = a0_v1155;
uint64_t a0_t1173 = (uint64_t)a0_udiv(a0_t1171,a0_t1172,64,0);
bool a0_t1174 = a0_t1169>a0_t1173;
a0_t1175 = a0_t1174;
}
a0_t1176 = a0_t1175;
}
if (a0_t1176) {
uint64_t a0_t1178 = (uint64_t)(0ULL);
void* a0_t1179 = (void*)(uintptr_t)a0_t1178;
return a0_t1179;
}
uint64_t a0_t1184 = a0_v1154;
uint64_t a0_t1185 = (uint64_t)a0_t1184;
uint64_t a0_t1186 = a0_v1155;
uint64_t a0_t1187 = (uint64_t)a0_t1186;
void* a0_t1183 = calloc(a0_t1185,a0_t1187);
return a0_t1183;
}
static uint8_t* a0_f1189(uint64_t a0_v1190) {
uint64_t a0_t1194 = a0_v1190;
int64_t a0_t1195 = (int64_t)(1ULL);
int64_t a0_t1196 = (int64_t)(0ULL-(uint64_t)a0_t1195);
int64_t a0_t1197 = (int64_t)a0_t1196;
uint64_t a0_t1198 = (uint64_t)a0_t1197;
uint64_t a0_t1199 = (uint64_t)a0_t1198;
bool a0_t1200 = a0_t1194>a0_t1199;
if (a0_t1200) {
uint64_t a0_t1202 = (uint64_t)(0ULL);
uint8_t* a0_t1203 = (uint8_t*)(uintptr_t)a0_t1202;
return a0_t1203;
}
uint64_t a0_t1208 = a0_v1190;
uint64_t a0_t1209 = (uint64_t)a0_t1208;
void* a0_t1207 = malloc(a0_t1209);
uint8_t* a0_t1210 = (uint8_t*)a0_t1207;
return a0_t1210;
}
static void a0_f1212(uint8_t* a0_v1213) {
uint8_t* a0_t1217 = a0_v1213;
void* a0_t1218 = (void*)a0_t1217;
free(a0_t1218);
a0_unit a0_t1216 = {};
}
static a0_s1223 a0_f1220(uint64_t a0_v1221,uint64_t a0_v1222) {
uint64_t a0_t1225 = a0_v1221;
uint64_t a0_t1226 = (uint64_t)(0ULL);
bool a0_t1227 = a0_t1225==a0_t1226;
bool a0_t1232 = a0_t1227;
if (!a0_t1232) {
uint64_t a0_t1230 = a0_v1222;
bool a0_t1229 = a0_f1116(a0_t1230);
bool a0_t1231 = !a0_t1229;
a0_t1232 = a0_t1231;
}
if (a0_t1232) {
int32_t a0_t1236 = a0_c1099;
a0_s1223 a0_t1235;__builtin_memset(&a0_t1235,0,sizeof(a0_t1235));
a0_t1235.tag=1U;
a0_t1235.payload.v1.a0_m7373=a0_t1236;
return a0_t1235;
}
uint64_t a0_t1239;
uint64_t a0_t1240 = a0_v1222;
uint64_t a0_t1241 = (uint64_t)_Alignof(void*);
uint64_t a0_t1242 = (uint64_t)a0_t1241;
bool a0_t1243 = a0_t1240<a0_t1242;
if (a0_t1243) {
uint64_t a0_t1245 = (uint64_t)_Alignof(void*);
uint64_t a0_t1246 = (uint64_t)a0_t1245;
a0_t1239 = a0_t1246;goto a0_yield1239;
}
else {
{
uint64_t a0_t1250 = a0_v1222;
a0_t1239 = a0_t1250;goto a0_yield1239;
}
}
a0_yield1239:;
uint64_t a0_v1252 = a0_t1239;
uint64_t a0_t1253 = (uint64_t)sizeof(void*);
uint64_t a0_t1254 = (uint64_t)a0_t1253;
uint64_t a0_v1255 = a0_t1254;
uint64_t a0_t1256 = a0_v1252;
uint64_t a0_t1258 = a0_f1106();
uint64_t a0_t1259 = a0_v1255;
uint64_t a0_t1260 = (uint64_t)((uint64_t)a0_t1258-(uint64_t)a0_t1259);
bool a0_t1261 = a0_t1256>a0_t1260;
bool a0_t1272 = a0_t1261;
if (!a0_t1272) {
uint64_t a0_t1262 = a0_v1221;
uint64_t a0_t1264 = a0_f1106();
uint64_t a0_t1265 = a0_v1255;
uint64_t a0_t1266 = (uint64_t)((uint64_t)a0_t1264-(uint64_t)a0_t1265);
uint64_t a0_t1267 = a0_v1252;
uint64_t a0_t1268 = (uint64_t)(1ULL);
uint64_t a0_t1269 = (uint64_t)((uint64_t)a0_t1267-(uint64_t)a0_t1268);
uint64_t a0_t1270 = (uint64_t)((uint64_t)a0_t1266-(uint64_t)a0_t1269);
bool a0_t1271 = a0_t1262>a0_t1270;
a0_t1272 = a0_t1271;
}
if (a0_t1272) {
int32_t a0_t1276 = a0_c1103;
a0_s1223 a0_t1275;__builtin_memset(&a0_t1275,0,sizeof(a0_t1275));
a0_t1275.tag=1U;
a0_t1275.payload.v1.a0_m7373=a0_t1276;
return a0_t1275;
}
uint64_t a0_t1281 = a0_v1221;
uint64_t a0_t1282 = a0_v1255;
uint64_t a0_t1283 = (uint64_t)((uint64_t)a0_t1281+(uint64_t)a0_t1282);
uint64_t a0_t1284 = a0_v1252;
uint64_t a0_t1285 = (uint64_t)((uint64_t)a0_t1283+(uint64_t)a0_t1284);
uint64_t a0_t1286 = (uint64_t)(1ULL);
uint64_t a0_t1287 = (uint64_t)((uint64_t)a0_t1285-(uint64_t)a0_t1286);
uint64_t a0_t1288 = (uint64_t)a0_t1287;
void* a0_t1280 = malloc(a0_t1288);
void* a0_v1289 = a0_t1280;
void* a0_t1290 = a0_v1289;
uint64_t a0_t1291 = (uint64_t)(0ULL);
void* a0_t1292 = (void*)(uintptr_t)a0_t1291;
bool a0_t1293 = a0_t1290==a0_t1292;
if (a0_t1293) {
int32_t a0_t1297 = a0_c1101;
a0_s1223 a0_t1296;__builtin_memset(&a0_t1296,0,sizeof(a0_t1296));
a0_t1296.tag=1U;
a0_t1296.payload.v1.a0_m7373=a0_t1297;
return a0_t1296;
}
void* a0_t1300 = a0_v1289;
uint64_t a0_t1301 = (uint64_t)(uintptr_t)a0_t1300;
uint64_t a0_t1302 = a0_v1255;
uint64_t a0_t1303 = (uint64_t)((uint64_t)a0_t1301+(uint64_t)a0_t1302);
uint64_t a0_v1304 = a0_t1303;
uint64_t a0_t1305 = a0_v1304;
uint64_t a0_t1306 = a0_v1252;
uint64_t a0_t1307 = a0_v1304;
uint64_t a0_t1308 = a0_v1252;
uint64_t a0_t1309 = (uint64_t)a0_udiv(a0_t1307,a0_t1308,64,1);
uint64_t a0_t1310 = (uint64_t)((uint64_t)a0_t1306-(uint64_t)a0_t1309);
uint64_t a0_t1311 = a0_v1252;
uint64_t a0_t1312 = (uint64_t)a0_udiv(a0_t1310,a0_t1311,64,1);
uint64_t a0_t1313 = (uint64_t)((uint64_t)a0_t1305+(uint64_t)a0_t1312);
uint64_t a0_v1314 = a0_t1313;
uint64_t a0_t1315 = a0_v1314;
uint64_t a0_t1316 = a0_v1255;
uint64_t a0_t1317 = (uint64_t)((uint64_t)a0_t1315-(uint64_t)a0_t1316);
void** a0_t1318 = (void**)(uintptr_t)a0_t1317;
void *a0_p1319 = a0_t1318;
void* a0_t1320 = a0_v1289;
__builtin_memcpy(a0_p1319,&a0_t1320,sizeof(a0_t1320));
uint64_t a0_t1324 = a0_v1314;
uint8_t* a0_t1325 = (uint8_t*)(uintptr_t)a0_t1324;
a0_s1223 a0_t1323;__builtin_memset(&a0_t1323,0,sizeof(a0_t1323));
a0_t1323.tag=0U;
a0_t1323.payload.v0.a0_m7371=a0_t1325;
return a0_t1323;
}
static void a0_f1327(uint8_t* a0_v1328) {
uint8_t* a0_t1330 = a0_v1328;
uint64_t a0_t1331 = (uint64_t)(0ULL);
uint8_t* a0_t1332 = (uint8_t*)(uintptr_t)a0_t1331;
bool a0_t1333 = a0_t1330!=a0_t1332;
if (a0_t1333) {
uint8_t* a0_t1337 = a0_v1328;
uint64_t a0_t1338 = (uint64_t)(uintptr_t)a0_t1337;
uint64_t a0_t1339 = (uint64_t)sizeof(void*);
uint64_t a0_t1340 = (uint64_t)a0_t1339;
uint64_t a0_t1341 = (uint64_t)((uint64_t)a0_t1338-(uint64_t)a0_t1340);
void** a0_t1342 = (void**)(uintptr_t)a0_t1341;
void *a0_p1343 = a0_t1342;
void* a0_t1343;
__builtin_memcpy(&a0_t1343,a0_p1343,sizeof(a0_t1343));
free(a0_t1343);
a0_unit a0_t1336 = {};
}
}
static a0_s1223 a0_f1346(uint8_t* a0_v1347,uint64_t a0_v1348,uint64_t a0_v1349,uint64_t a0_v1350) {
uint8_t* a0_t1352 = a0_v1347;
uint64_t a0_t1353 = (uint64_t)(0ULL);
uint8_t* a0_t1354 = (uint8_t*)(uintptr_t)a0_t1353;
bool a0_t1355 = a0_t1352==a0_t1354;
bool a0_t1359 = a0_t1355;
if (!a0_t1359) {
uint64_t a0_t1356 = a0_v1348;
uint64_t a0_t1357 = (uint64_t)(0ULL);
bool a0_t1358 = a0_t1356==a0_t1357;
a0_t1359 = a0_t1358;
}
if (a0_t1359) {
int32_t a0_t1363 = a0_c1099;
a0_s1223 a0_t1362;__builtin_memset(&a0_t1362,0,sizeof(a0_t1362));
a0_t1362.tag=1U;
a0_t1362.payload.v1.a0_m7373=a0_t1363;
return a0_t1362;
}
uint8_t* a0_t1370;
{
uint64_t a0_t1368 = a0_v1349;
uint64_t a0_t1369 = a0_v1350;
a0_s1223 a0_t1367 = a0_f1220(a0_t1368,a0_t1369);
a0_s1223 a0_v7977 = a0_t1367;
a0_s1223 a0_t7986 = a0_v7977;
uint32_t a0_t7983 = a0_t7986.tag;
uint32_t a0_t7984 = (uint32_t)(1ULL);
bool a0_t7985 = a0_t7983==a0_t7984;
if (a0_t7985) {
a0_s1223 a0_t7989 = a0_v7977;
int32_t a0_t7988 = a0_t7989.payload.v1.a0_m7373;
a0_s1223 a0_t7980;__builtin_memset(&a0_t7980,0,sizeof(a0_t7980));
a0_t7980.tag=1U;
a0_t7980.payload.v1.a0_m7373=a0_t7988;
return a0_t7980;
}
a0_s1223 a0_t7991 = a0_v7977;
uint8_t* a0_t7990 = a0_t7991.payload.v0.a0_m7371;
a0_t1370 = a0_t7990;goto a0_yield1370;
}
a0_yield1370:;
uint8_t* a0_v1371 = a0_t1370;
uint64_t a0_t1372;
uint64_t a0_t1373 = a0_v1348;
uint64_t a0_t1374 = a0_v1349;
bool a0_t1375 = a0_t1373<a0_t1374;
if (a0_t1375) {
uint64_t a0_t1377 = a0_v1348;
a0_t1372 = a0_t1377;goto a0_yield1372;
}
else {
{
uint64_t a0_t1381 = a0_v1349;
a0_t1372 = a0_t1381;goto a0_yield1372;
}
}
a0_yield1372:;
uint64_t a0_v1383 = a0_t1372;
uint8_t* a0_t1386 = a0_v1371;
void* a0_t1387 = (void*)a0_t1386;
uint8_t* a0_t1388 = a0_v1347;
void* a0_t1389 = (void*)a0_t1388;
uint64_t a0_t1390 = a0_v1383;
uint64_t a0_t1391 = (uint64_t)a0_t1390;
void* a0_t1385 = memcpy(a0_t1387,a0_t1389,a0_t1391);
uint8_t* a0_t1395 = a0_v1347;
a0_f1327(a0_t1395);
a0_unit a0_t1394 = {};
uint8_t* a0_t1399 = a0_v1371;
a0_s1223 a0_t1398;__builtin_memset(&a0_t1398,0,sizeof(a0_t1398));
a0_t1398.tag=0U;
a0_t1398.payload.v0.a0_m7371=a0_t1399;
return a0_t1398;
}
static a0_s1409 a0_f1407(uint64_t a0_v1408) {
uint64_t a0_t1411 = a0_v1408;
uint64_t a0_t1412 = (uint64_t)(0ULL);
bool a0_t1413 = a0_t1411==a0_t1412;
bool a0_t1418 = a0_t1413;
if (!a0_t1418) {
uint64_t a0_t1414 = a0_v1408;
uint64_t a0_t1416 = a0_f1106();
bool a0_t1417 = a0_t1414>a0_t1416;
a0_t1418 = a0_t1417;
}
if (a0_t1418) {
int32_t a0_t1422 = a0_c1099;
a0_s1409 a0_t1421;__builtin_memset(&a0_t1421,0,sizeof(a0_t1421));
a0_t1421.tag=1U;
a0_t1421.payload.v1.a0_m7377=a0_t1422;
return a0_t1421;
}
uint64_t a0_t1427 = a0_v1408;
uint64_t a0_t1428 = (uint64_t)a0_t1427;
void* a0_t1426 = malloc(a0_t1428);
uint8_t* a0_t1429 = (uint8_t*)a0_t1426;
uint8_t* a0_v1430 = a0_t1429;
uint8_t* a0_t1431 = a0_v1430;
uint64_t a0_t1432 = (uint64_t)(0ULL);
uint8_t* a0_t1433 = (uint8_t*)(uintptr_t)a0_t1432;
bool a0_t1434 = a0_t1431==a0_t1433;
if (a0_t1434) {
int32_t a0_t1438 = a0_c1101;
a0_s1409 a0_t1437;__builtin_memset(&a0_t1437,0,sizeof(a0_t1437));
a0_t1437.tag=1U;
a0_t1437.payload.v1.a0_m7377=a0_t1438;
return a0_t1437;
}
uint8_t* a0_t1445 = a0_v1430;
uint64_t a0_t1447 = (uint64_t)(0ULL);
uint64_t a0_t1449 = a0_v1408;
bool a0_t1451 = true;
a0_s1401 a0_t1443;
a0_t1443.a0_m1403 = a0_t1445;
a0_t1443.a0_m1404 = a0_t1447;
a0_t1443.a0_m1405 = a0_t1449;
a0_t1443.a0_m1406 = a0_t1451;
a0_s1409 a0_t1442;__builtin_memset(&a0_t1442,0,sizeof(a0_t1442));
a0_t1442.tag=0U;
a0_t1442.payload.v0.a0_m7375=a0_t1443;
return a0_t1442;
}
static a0_s1409 a0_f1453(uint8_t* a0_v1454,uint64_t a0_v1455) {
int64_t a0_t1457 = (int64_t)(1ULL);
int64_t a0_t1458 = (int64_t)(0ULL-(uint64_t)a0_t1457);
int64_t a0_t1459 = (int64_t)a0_t1458;
uint64_t a0_t1460 = (uint64_t)a0_t1459;
uint64_t a0_t1461 = (uint64_t)a0_t1460;
uint64_t a0_v1462 = a0_t1461;
uint8_t* a0_t1463 = a0_v1454;
uint64_t a0_t1464 = (uint64_t)(0ULL);
uint8_t* a0_t1465 = (uint8_t*)(uintptr_t)a0_t1464;
bool a0_t1466 = a0_t1463==a0_t1465;
bool a0_t1470 = a0_t1466;
if (!a0_t1470) {
uint64_t a0_t1467 = a0_v1455;
uint64_t a0_t1468 = (uint64_t)(0ULL);
bool a0_t1469 = a0_t1467==a0_t1468;
a0_t1470 = a0_t1469;
}
bool a0_t1475 = a0_t1470;
if (!a0_t1475) {
uint64_t a0_t1471 = a0_v1455;
uint64_t a0_t1473 = a0_f1106();
bool a0_t1474 = a0_t1471>a0_t1473;
a0_t1475 = a0_t1474;
}
bool a0_t1482 = a0_t1475;
if (!a0_t1482) {
uint8_t* a0_t1476 = a0_v1454;
uint64_t a0_t1477 = (uint64_t)(uintptr_t)a0_t1476;
uint64_t a0_t1478 = a0_v1462;
uint64_t a0_t1479 = a0_v1455;
uint64_t a0_t1480 = (uint64_t)((uint64_t)a0_t1478-(uint64_t)a0_t1479);
bool a0_t1481 = a0_t1477>a0_t1480;
a0_t1482 = a0_t1481;
}
if (a0_t1482) {
int32_t a0_t1486 = a0_c1099;
a0_s1409 a0_t1485;__builtin_memset(&a0_t1485,0,sizeof(a0_t1485));
a0_t1485.tag=1U;
a0_t1485.payload.v1.a0_m7377=a0_t1486;
return a0_t1485;
}
uint8_t* a0_t1493 = a0_v1454;
uint64_t a0_t1495 = (uint64_t)(0ULL);
uint64_t a0_t1497 = a0_v1455;
bool a0_t1499 = false;
a0_s1401 a0_t1491;
a0_t1491.a0_m1403 = a0_t1493;
a0_t1491.a0_m1404 = a0_t1495;
a0_t1491.a0_m1405 = a0_t1497;
a0_t1491.a0_m1406 = a0_t1499;
a0_s1409 a0_t1490;__builtin_memset(&a0_t1490,0,sizeof(a0_t1490));
a0_t1490.tag=0U;
a0_t1490.payload.v0.a0_m7375=a0_t1491;
return a0_t1490;
}
static void a0_f1501(a0_s1401* a0_v1503) {
a0_s1401* a0_t1505 = a0_v1503;
void *a0_p1506 = (uint8_t*)a0_t1505 + 24ULL;
bool a0_t1506;
__builtin_memcpy(&a0_t1506,a0_p1506,sizeof(a0_t1506));
if (a0_t1506) {
a0_s1401* a0_t1510 = a0_v1503;
void *a0_p1511 = (uint8_t*)a0_t1510 + 0ULL;
uint8_t* a0_t1511;
__builtin_memcpy(&a0_t1511,a0_p1511,sizeof(a0_t1511));
void* a0_t1512 = (void*)a0_t1511;
free(a0_t1512);
a0_unit a0_t1509 = {};
}
a0_s1401* a0_t1515 = a0_v1503;
void *a0_p1516 = (uint8_t*)a0_t1515 + 0ULL;
uint64_t a0_t1517 = (uint64_t)(0ULL);
uint8_t* a0_t1518 = (uint8_t*)(uintptr_t)a0_t1517;
__builtin_memcpy(a0_p1516,&a0_t1518,sizeof(a0_t1518));
a0_s1401* a0_t1520 = a0_v1503;
void *a0_p1521 = (uint8_t*)a0_t1520 + 8ULL;
uint64_t a0_t1522 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p1521,&a0_t1522,sizeof(a0_t1522));
a0_s1401* a0_t1524 = a0_v1503;
void *a0_p1525 = (uint8_t*)a0_t1524 + 16ULL;
uint64_t a0_t1526 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p1525,&a0_t1526,sizeof(a0_t1526));
a0_s1401* a0_t1528 = a0_v1503;
void *a0_p1529 = (uint8_t*)a0_t1528 + 24ULL;
bool a0_t1530 = false;
__builtin_memcpy(a0_p1529,&a0_t1530,sizeof(a0_t1530));
}
static void a0_f1532(a0_s1401* a0_v1533) {
a0_s1401* a0_t1535 = a0_v1533;
void *a0_p1536 = (uint8_t*)a0_t1535 + 8ULL;
uint64_t a0_t1537 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p1536,&a0_t1537,sizeof(a0_t1537));
}
static uint64_t a0_f1539(a0_s1401* a0_v1540) {
a0_s1401* a0_t1542 = a0_v1540;
void *a0_p1543 = (uint8_t*)a0_t1542 + 8ULL;
uint64_t a0_t1543;
__builtin_memcpy(&a0_t1543,a0_p1543,sizeof(a0_t1543));
return a0_t1543;
}
static uint64_t a0_f1545(a0_s1401* a0_v1546) {
a0_s1401* a0_t1548 = a0_v1546;
void *a0_p1549 = (uint8_t*)a0_t1548 + 16ULL;
uint64_t a0_t1549;
__builtin_memcpy(&a0_t1549,a0_p1549,sizeof(a0_t1549));
a0_s1401* a0_t1550 = a0_v1546;
void *a0_p1551 = (uint8_t*)a0_t1550 + 8ULL;
uint64_t a0_t1551;
__builtin_memcpy(&a0_t1551,a0_p1551,sizeof(a0_t1551));
uint64_t a0_t1552 = (uint64_t)((uint64_t)a0_t1549-(uint64_t)a0_t1551);
return a0_t1552;
}
static a0_s1223 a0_f1554(a0_s1401* a0_v1555,uint64_t a0_v1556,uint64_t a0_v1557) {
uint64_t a0_t1559 = a0_v1556;
uint64_t a0_t1560 = (uint64_t)(0ULL);
bool a0_t1561 = a0_t1559==a0_t1560;
bool a0_t1566 = a0_t1561;
if (!a0_t1566) {
uint64_t a0_t1564 = a0_v1557;
bool a0_t1563 = a0_f1116(a0_t1564);
bool a0_t1565 = !a0_t1563;
a0_t1566 = a0_t1565;
}
bool a0_t1571 = a0_t1566;
if (!a0_t1571) {
a0_s1401* a0_t1567 = a0_v1555;
uint64_t a0_t1568 = (uint64_t)(0ULL);
a0_s1401* a0_t1569 = (a0_s1401*)(uintptr_t)a0_t1568;
bool a0_t1570 = a0_t1567==a0_t1569;
a0_t1571 = a0_t1570;
}
bool a0_t1577 = a0_t1571;
if (!a0_t1577) {
a0_s1401* a0_t1572 = a0_v1555;
void *a0_p1573 = (uint8_t*)a0_t1572 + 0ULL;
uint8_t* a0_t1573;
__builtin_memcpy(&a0_t1573,a0_p1573,sizeof(a0_t1573));
uint64_t a0_t1574 = (uint64_t)(0ULL);
uint8_t* a0_t1575 = (uint8_t*)(uintptr_t)a0_t1574;
bool a0_t1576 = a0_t1573==a0_t1575;
a0_t1577 = a0_t1576;
}
bool a0_t1583 = a0_t1577;
if (!a0_t1583) {
a0_s1401* a0_t1578 = a0_v1555;
void *a0_p1579 = (uint8_t*)a0_t1578 + 8ULL;
uint64_t a0_t1579;
__builtin_memcpy(&a0_t1579,a0_p1579,sizeof(a0_t1579));
a0_s1401* a0_t1580 = a0_v1555;
void *a0_p1581 = (uint8_t*)a0_t1580 + 16ULL;
uint64_t a0_t1581;
__builtin_memcpy(&a0_t1581,a0_p1581,sizeof(a0_t1581));
bool a0_t1582 = a0_t1579>a0_t1581;
a0_t1583 = a0_t1582;
}
if (a0_t1583) {
int32_t a0_t1587 = a0_c1099;
a0_s1223 a0_t1586;__builtin_memset(&a0_t1586,0,sizeof(a0_t1586));
a0_t1586.tag=1U;
a0_t1586.payload.v1.a0_m7373=a0_t1587;
return a0_t1586;
}
a0_s1401* a0_t1590 = a0_v1555;
void *a0_p1591 = (uint8_t*)a0_t1590 + 0ULL;
uint8_t* a0_t1591;
__builtin_memcpy(&a0_t1591,a0_p1591,sizeof(a0_t1591));
uint64_t a0_t1592 = (uint64_t)(uintptr_t)a0_t1591;
a0_s1401* a0_t1593 = a0_v1555;
void *a0_p1594 = (uint8_t*)a0_t1593 + 8ULL;
uint64_t a0_t1594;
__builtin_memcpy(&a0_t1594,a0_p1594,sizeof(a0_t1594));
uint64_t a0_t1595 = (uint64_t)((uint64_t)a0_t1592+(uint64_t)a0_t1594);
uint64_t a0_v1596 = a0_t1595;
uint64_t a0_t1597 = a0_v1557;
uint64_t a0_t1598 = a0_v1596;
uint64_t a0_t1599 = a0_v1557;
uint64_t a0_t1600 = (uint64_t)a0_udiv(a0_t1598,a0_t1599,64,1);
uint64_t a0_t1601 = (uint64_t)((uint64_t)a0_t1597-(uint64_t)a0_t1600);
uint64_t a0_t1602 = a0_v1557;
uint64_t a0_t1603 = (uint64_t)a0_udiv(a0_t1601,a0_t1602,64,1);
uint64_t a0_v1604 = a0_t1603;
a0_s1401* a0_t1605 = a0_v1555;
void *a0_p1606 = (uint8_t*)a0_t1605 + 16ULL;
uint64_t a0_t1606;
__builtin_memcpy(&a0_t1606,a0_p1606,sizeof(a0_t1606));
a0_s1401* a0_t1607 = a0_v1555;
void *a0_p1608 = (uint8_t*)a0_t1607 + 8ULL;
uint64_t a0_t1608;
__builtin_memcpy(&a0_t1608,a0_p1608,sizeof(a0_t1608));
uint64_t a0_t1609 = (uint64_t)((uint64_t)a0_t1606-(uint64_t)a0_t1608);
uint64_t a0_v1610 = a0_t1609;
uint64_t a0_t1611 = a0_v1604;
uint64_t a0_t1612 = a0_v1610;
bool a0_t1613 = a0_t1611>a0_t1612;
bool a0_t1619 = a0_t1613;
if (!a0_t1619) {
uint64_t a0_t1614 = a0_v1556;
uint64_t a0_t1615 = a0_v1610;
uint64_t a0_t1616 = a0_v1604;
uint64_t a0_t1617 = (uint64_t)((uint64_t)a0_t1615-(uint64_t)a0_t1616);
bool a0_t1618 = a0_t1614>a0_t1617;
a0_t1619 = a0_t1618;
}
if (a0_t1619) {
int32_t a0_t1623 = a0_c1103;
a0_s1223 a0_t1622;__builtin_memset(&a0_t1622,0,sizeof(a0_t1622));
a0_t1622.tag=1U;
a0_t1622.payload.v1.a0_m7373=a0_t1623;
return a0_t1622;
}
a0_s1401* a0_t1626 = a0_v1555;
void *a0_p1627 = (uint8_t*)a0_t1626 + 0ULL;
uint8_t* a0_t1627;
__builtin_memcpy(&a0_t1627,a0_p1627,sizeof(a0_t1627));
a0_s1401* a0_t1628 = a0_v1555;
void *a0_p1629 = (uint8_t*)a0_t1628 + 8ULL;
uint64_t a0_t1629;
__builtin_memcpy(&a0_t1629,a0_p1629,sizeof(a0_t1629));
uint8_t* a0_t1630 = a0_t1627+a0_t1629;
uint64_t a0_t1631 = a0_v1604;
uint8_t* a0_t1632 = a0_t1630+a0_t1631;
uint8_t* a0_v1633 = a0_t1632;
a0_s1401* a0_t1634 = a0_v1555;
void *a0_p1635 = (uint8_t*)a0_t1634 + 8ULL;
a0_s1401* a0_t1636 = a0_v1555;
void *a0_p1637 = (uint8_t*)a0_t1636 + 8ULL;
uint64_t a0_t1637;
__builtin_memcpy(&a0_t1637,a0_p1637,sizeof(a0_t1637));
uint64_t a0_t1638 = a0_v1604;
uint64_t a0_t1639 = (uint64_t)((uint64_t)a0_t1637+(uint64_t)a0_t1638);
uint64_t a0_t1640 = a0_v1556;
uint64_t a0_t1641 = (uint64_t)((uint64_t)a0_t1639+(uint64_t)a0_t1640);
__builtin_memcpy(a0_p1635,&a0_t1641,sizeof(a0_t1641));
uint8_t* a0_t1645 = a0_v1633;
a0_s1223 a0_t1644;__builtin_memset(&a0_t1644,0,sizeof(a0_t1644));
a0_t1644.tag=0U;
a0_t1644.payload.v0.a0_m7371=a0_t1645;
return a0_t1644;
}
static a0_s1223 a0_f1698(a0_s1401* a0_v1699,uint8_t* a0_v1700,uint64_t a0_v1701,uint64_t a0_v1702,uint64_t a0_v1703) {
a0_s1401* a0_t1705 = a0_v1699;
uint64_t a0_t1706 = (uint64_t)(0ULL);
a0_s1401* a0_t1707 = (a0_s1401*)(uintptr_t)a0_t1706;
bool a0_t1708 = a0_t1705==a0_t1707;
bool a0_t1713 = a0_t1708;
if (!a0_t1713) {
uint8_t* a0_t1709 = a0_v1700;
uint64_t a0_t1710 = (uint64_t)(0ULL);
uint8_t* a0_t1711 = (uint8_t*)(uintptr_t)a0_t1710;
bool a0_t1712 = a0_t1709==a0_t1711;
a0_t1713 = a0_t1712;
}
bool a0_t1717 = a0_t1713;
if (!a0_t1717) {
uint64_t a0_t1714 = a0_v1701;
uint64_t a0_t1715 = (uint64_t)(0ULL);
bool a0_t1716 = a0_t1714==a0_t1715;
a0_t1717 = a0_t1716;
}
if (a0_t1717) {
int32_t a0_t1721 = a0_c1099;
a0_s1223 a0_t1720;__builtin_memset(&a0_t1720,0,sizeof(a0_t1720));
a0_t1720.tag=1U;
a0_t1720.payload.v1.a0_m7373=a0_t1721;
return a0_t1720;
}
uint8_t* a0_t1724 = a0_v1700;
uint64_t a0_t1725 = (uint64_t)(uintptr_t)a0_t1724;
uint64_t a0_v1726 = a0_t1725;
a0_s1401* a0_t1727 = a0_v1699;
void *a0_p1728 = (uint8_t*)a0_t1727 + 0ULL;
uint8_t* a0_t1728;
__builtin_memcpy(&a0_t1728,a0_p1728,sizeof(a0_t1728));
uint64_t a0_t1729 = (uint64_t)(uintptr_t)a0_t1728;
uint64_t a0_v1730 = a0_t1729;
uint64_t a0_t1731 = a0_v1726;
uint64_t a0_t1732 = a0_v1730;
bool a0_t1733 = a0_t1731<a0_t1732;
bool a0_t1740 = a0_t1733;
if (!a0_t1740) {
uint64_t a0_t1734 = a0_v1726;
uint64_t a0_t1735 = a0_v1730;
uint64_t a0_t1736 = (uint64_t)((uint64_t)a0_t1734-(uint64_t)a0_t1735);
a0_s1401* a0_t1737 = a0_v1699;
void *a0_p1738 = (uint8_t*)a0_t1737 + 8ULL;
uint64_t a0_t1738;
__builtin_memcpy(&a0_t1738,a0_p1738,sizeof(a0_t1738));
bool a0_t1739 = a0_t1736>a0_t1738;
a0_t1740 = a0_t1739;
}
bool a0_t1749 = a0_t1740;
if (!a0_t1749) {
uint64_t a0_t1741 = a0_v1701;
a0_s1401* a0_t1742 = a0_v1699;
void *a0_p1743 = (uint8_t*)a0_t1742 + 8ULL;
uint64_t a0_t1743;
__builtin_memcpy(&a0_t1743,a0_p1743,sizeof(a0_t1743));
uint64_t a0_t1744 = a0_v1726;
uint64_t a0_t1745 = a0_v1730;
uint64_t a0_t1746 = (uint64_t)((uint64_t)a0_t1744-(uint64_t)a0_t1745);
uint64_t a0_t1747 = (uint64_t)((uint64_t)a0_t1743-(uint64_t)a0_t1746);
bool a0_t1748 = a0_t1741>a0_t1747;
a0_t1749 = a0_t1748;
}
if (a0_t1749) {
int32_t a0_t1753 = a0_c1099;
a0_s1223 a0_t1752;__builtin_memset(&a0_t1752,0,sizeof(a0_t1752));
a0_t1752.tag=1U;
a0_t1752.payload.v1.a0_m7373=a0_t1753;
return a0_t1752;
}
uint8_t* a0_t1761;
{
a0_s1401* a0_t1758 = a0_v1699;
uint64_t a0_t1759 = a0_v1702;
uint64_t a0_t1760 = a0_v1703;
a0_s1223 a0_t1757 = a0_f1554(a0_t1758,a0_t1759,a0_t1760);
a0_s1223 a0_v7992 = a0_t1757;
a0_s1223 a0_t8001 = a0_v7992;
uint32_t a0_t7998 = a0_t8001.tag;
uint32_t a0_t7999 = (uint32_t)(1ULL);
bool a0_t8000 = a0_t7998==a0_t7999;
if (a0_t8000) {
a0_s1223 a0_t8004 = a0_v7992;
int32_t a0_t8003 = a0_t8004.payload.v1.a0_m7373;
a0_s1223 a0_t7995;__builtin_memset(&a0_t7995,0,sizeof(a0_t7995));
a0_t7995.tag=1U;
a0_t7995.payload.v1.a0_m7373=a0_t8003;
return a0_t7995;
}
a0_s1223 a0_t8006 = a0_v7992;
uint8_t* a0_t8005 = a0_t8006.payload.v0.a0_m7371;
a0_t1761 = a0_t8005;goto a0_yield1761;
}
a0_yield1761:;
uint8_t* a0_v1762 = a0_t1761;
uint64_t a0_t1763;
uint64_t a0_t1764 = a0_v1701;
uint64_t a0_t1765 = a0_v1702;
bool a0_t1766 = a0_t1764<a0_t1765;
if (a0_t1766) {
uint64_t a0_t1768 = a0_v1701;
a0_t1763 = a0_t1768;goto a0_yield1763;
}
else {
{
uint64_t a0_t1772 = a0_v1702;
a0_t1763 = a0_t1772;goto a0_yield1763;
}
}
a0_yield1763:;
uint64_t a0_v1774 = a0_t1763;
uint8_t* a0_t1777 = a0_v1762;
void* a0_t1778 = (void*)a0_t1777;
uint8_t* a0_t1779 = a0_v1700;
void* a0_t1780 = (void*)a0_t1779;
uint64_t a0_t1781 = a0_v1774;
uint64_t a0_t1782 = (uint64_t)a0_t1781;
void* a0_t1776 = memcpy(a0_t1778,a0_t1780,a0_t1782);
uint8_t* a0_t1786 = a0_v1762;
a0_s1223 a0_t1785;__builtin_memset(&a0_t1785,0,sizeof(a0_t1785));
a0_t1785.tag=0U;
a0_t1785.payload.v0.a0_m7371=a0_t1786;
return a0_t1785;
}
static a0_s1801 a0_f1799(uint64_t a0_v1800) {
a0_s1401 a0_t1806;
{
uint64_t a0_t1805 = a0_v1800;
a0_s1409 a0_t1804 = a0_f1407(a0_t1805);
a0_s1409 a0_v8007 = a0_t1804;
a0_s1409 a0_t8016 = a0_v8007;
uint32_t a0_t8013 = a0_t8016.tag;
uint32_t a0_t8014 = (uint32_t)(1ULL);
bool a0_t8015 = a0_t8013==a0_t8014;
if (a0_t8015) {
a0_s1409 a0_t8019 = a0_v8007;
int32_t a0_t8018 = a0_t8019.payload.v1.a0_m7377;
a0_s1801 a0_t8010;__builtin_memset(&a0_t8010,0,sizeof(a0_t8010));
a0_t8010.tag=1U;
a0_t8010.payload.v1.a0_m7381=a0_t8018;
return a0_t8010;
}
a0_s1409 a0_t8021 = a0_v8007;
a0_s1401 a0_t8020 = a0_t8021.payload.v0.a0_m7375;
a0_t1806 = a0_t8020;goto a0_yield1806;
}
a0_yield1806:;
a0_s1401 a0_v1807 = a0_t1806;
a0_s1797 a0_t1809 = a0_f8022();
a0_s1797 a0_v1810 = a0_t1809;
a0_s1401 a0_t1815 = a0_v1807;
a0_s1797 a0_t1817 = a0_v1810;
a0_s1794 a0_t1813;
a0_t1813.a0_m1796 = a0_t1815;
a0_t1813.a0_m1798 = a0_t1817;
a0_s1801 a0_t1812;__builtin_memset(&a0_t1812,0,sizeof(a0_t1812));
a0_t1812.tag=0U;
a0_t1812.payload.v0.a0_m7379=a0_t1813;
return a0_t1812;
}
static a0_s1801 a0_f1819(uint8_t* a0_v1820,uint64_t a0_v1821) {
a0_s1401 a0_t1827;
{
uint8_t* a0_t1825 = a0_v1820;
uint64_t a0_t1826 = a0_v1821;
a0_s1409 a0_t1824 = a0_f1453(a0_t1825,a0_t1826);
a0_s1409 a0_v8033 = a0_t1824;
a0_s1409 a0_t8042 = a0_v8033;
uint32_t a0_t8039 = a0_t8042.tag;
uint32_t a0_t8040 = (uint32_t)(1ULL);
bool a0_t8041 = a0_t8039==a0_t8040;
if (a0_t8041) {
a0_s1409 a0_t8045 = a0_v8033;
int32_t a0_t8044 = a0_t8045.payload.v1.a0_m7377;
a0_s1801 a0_t8036;__builtin_memset(&a0_t8036,0,sizeof(a0_t8036));
a0_t8036.tag=1U;
a0_t8036.payload.v1.a0_m7381=a0_t8044;
return a0_t8036;
}
a0_s1409 a0_t8047 = a0_v8033;
a0_s1401 a0_t8046 = a0_t8047.payload.v0.a0_m7375;
a0_t1827 = a0_t8046;goto a0_yield1827;
}
a0_yield1827:;
a0_s1401 a0_v1828 = a0_t1827;
a0_s1797 a0_t1830 = a0_f8022();
a0_s1797 a0_v1831 = a0_t1830;
a0_s1401 a0_t1836 = a0_v1828;
a0_s1797 a0_t1838 = a0_v1831;
a0_s1794 a0_t1834;
a0_t1834.a0_m1796 = a0_t1836;
a0_t1834.a0_m1798 = a0_t1838;
a0_s1801 a0_t1833;__builtin_memset(&a0_t1833,0,sizeof(a0_t1833));
a0_t1833.tag=0U;
a0_t1833.payload.v0.a0_m7379=a0_t1834;
return a0_t1833;
}
static void a0_f1840(a0_s1794* a0_v1842) {
a0_s1794* a0_t1846 = a0_v1842;
void *a0_p1847 = (uint8_t*)a0_t1846 + 0ULL;
a0_s1401* a0_t1848 = a0_p1847;
a0_s1401* a0_t1849 = (a0_s1401*)a0_t1848;
a0_f1501(a0_t1849);
a0_unit a0_t1845 = {};
a0_s1794* a0_t1853 = a0_v1842;
void *a0_p1854 = (uint8_t*)a0_t1853 + 32ULL;
a0_s1797* a0_t1855 = a0_p1854;
a0_s1797* a0_t1857 = (a0_s1797*)a0_t1855;
a0_f8050(a0_t1857);
a0_unit a0_t1852 = {};
}
static void a0_f1859(a0_s1794* a0_v1860) {
a0_s1794* a0_t1864 = a0_v1860;
void *a0_p1865 = (uint8_t*)a0_t1864 + 0ULL;
a0_s1401* a0_t1866 = a0_p1865;
a0_s1401* a0_t1867 = (a0_s1401*)a0_t1866;
a0_f1532(a0_t1867);
a0_unit a0_t1863 = {};
a0_s1794* a0_t1869 = a0_v1860;
void *a0_p1870 = (uint8_t*)a0_t1869 + 32ULL;
void *a0_p1871 = (uint8_t*)a0_p1870 + 8ULL;
uint64_t a0_t1872 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p1871,&a0_t1872,sizeof(a0_t1872));
}
static uint64_t a0_f1874(a0_s1794* a0_v1875) {
a0_s1794* a0_t1877 = a0_v1875;
void *a0_p1878 = (uint8_t*)a0_t1877 + 0ULL;
a0_s1401 a0_t1878;
__builtin_memcpy(&a0_t1878,a0_p1878,sizeof(a0_t1878));
uint64_t a0_t1879 = a0_t1878.a0_m1404;
return a0_t1879;
}
static a0_s1223 a0_f1881(a0_s1794* a0_v1882,uint64_t a0_v1883,uint64_t a0_v1884) {
a0_s1794* a0_t1886 = a0_v1882;
void *a0_p1887 = (uint8_t*)a0_t1886 + 0ULL;
a0_s1401 a0_t1887;
__builtin_memcpy(&a0_t1887,a0_p1887,sizeof(a0_t1887));
uint64_t a0_t1888 = a0_t1887.a0_m1404;
uint64_t a0_v1889 = a0_t1888;
uint8_t* a0_t1898;
{
a0_s1794* a0_t1892 = a0_v1882;
void *a0_p1893 = (uint8_t*)a0_t1892 + 0ULL;
a0_s1401* a0_t1894 = a0_p1893;
a0_s1401* a0_t1895 = (a0_s1401*)a0_t1894;
uint64_t a0_t1896 = a0_v1883;
uint64_t a0_t1897 = a0_v1884;
a0_s1223 a0_t1891 = a0_f1554(a0_t1895,a0_t1896,a0_t1897);
a0_s1223 a0_v8071 = a0_t1891;
a0_s1223 a0_t8080 = a0_v8071;
uint32_t a0_t8077 = a0_t8080.tag;
uint32_t a0_t8078 = (uint32_t)(1ULL);
bool a0_t8079 = a0_t8077==a0_t8078;
if (a0_t8079) {
a0_s1223 a0_t8083 = a0_v8071;
int32_t a0_t8082 = a0_t8083.payload.v1.a0_m7373;
a0_s1223 a0_t8074;__builtin_memset(&a0_t8074,0,sizeof(a0_t8074));
a0_t8074.tag=1U;
a0_t8074.payload.v1.a0_m7373=a0_t8082;
return a0_t8074;
}
a0_s1223 a0_t8085 = a0_v8071;
uint8_t* a0_t8084 = a0_t8085.payload.v0.a0_m7371;
a0_t1898 = a0_t8084;goto a0_yield1898;
}
a0_yield1898:;
uint8_t* a0_v1899 = a0_t1898;
uint8_t* a0_t1902 = a0_v1899;
uint64_t a0_t1904 = a0_v1883;
uint64_t a0_t1906 = a0_v1889;
uint64_t a0_t1908 = a0_v1884;
a0_s1788 a0_t1900;
a0_t1900.a0_m1790 = a0_t1902;
a0_t1900.a0_m1791 = a0_t1904;
a0_t1900.a0_m1792 = a0_t1906;
a0_t1900.a0_m1793 = a0_t1908;
a0_s1788 a0_v1909 = a0_t1900;
a0_s1794* a0_t1912 = a0_v1882;
void *a0_p1913 = (uint8_t*)a0_t1912 + 32ULL;
a0_s1797* a0_t1914 = a0_p1913;
a0_s1797* a0_t1915 = (a0_s1797*)a0_t1914;
a0_s1788 a0_t1916 = a0_v1909;
bool a0_t1911 = a0_f8086(a0_t1915,a0_t1916);
bool a0_t1917 = !a0_t1911;
if (a0_t1917) {
a0_s1794* a0_t1919 = a0_v1882;
void *a0_p1920 = (uint8_t*)a0_t1919 + 0ULL;
void *a0_p1921 = (uint8_t*)a0_p1920 + 8ULL;
uint64_t a0_t1922 = a0_v1889;
__builtin_memcpy(a0_p1921,&a0_t1922,sizeof(a0_t1922));
int32_t a0_t1926 = a0_c1101;
a0_s1223 a0_t1925;__builtin_memset(&a0_t1925,0,sizeof(a0_t1925));
a0_t1925.tag=1U;
a0_t1925.payload.v1.a0_m7373=a0_t1926;
return a0_t1925;
}
uint8_t* a0_t1931 = a0_v1899;
a0_s1223 a0_t1930;__builtin_memset(&a0_t1930,0,sizeof(a0_t1930));
a0_t1930.tag=0U;
a0_t1930.payload.v0.a0_m7371=a0_t1931;
return a0_t1930;
}
static a0_s1938 a0_f1933(a0_s1794* a0_v1934,uint8_t* a0_v1935,uint64_t a0_v1936,uint64_t a0_v1937) {
a0_s1794* a0_t1940 = a0_v1934;
void *a0_p1941 = (uint8_t*)a0_t1940 + 32ULL;
a0_s1797 a0_t1941;
__builtin_memcpy(&a0_t1941,a0_p1941,sizeof(a0_t1941));
uint64_t a0_t1942 = a0_t1941.a0_m7324;
uint64_t a0_t1943 = (uint64_t)(0ULL);
bool a0_t1944 = a0_t1942==a0_t1943;
if (a0_t1944) {
int32_t a0_t1948 = a0_c1105;
a0_s1938 a0_t1947;__builtin_memset(&a0_t1947,0,sizeof(a0_t1947));
a0_t1947.tag=1U;
a0_t1947.payload.v1.a0_m7331=a0_t1948;
return a0_t1947;
}
a0_s1794* a0_t1951 = a0_v1934;
void *a0_p1952 = (uint8_t*)a0_t1951 + 32ULL;
a0_s1797 a0_t1952;
__builtin_memcpy(&a0_t1952,a0_p1952,sizeof(a0_t1952));
a0_s1788* a0_t1953 = a0_t1952.a0_m7322;
a0_s1794* a0_t1954 = a0_v1934;
void *a0_p1955 = (uint8_t*)a0_t1954 + 32ULL;
a0_s1797 a0_t1955;
__builtin_memcpy(&a0_t1955,a0_p1955,sizeof(a0_t1955));
uint64_t a0_t1956 = a0_t1955.a0_m7324;
uint64_t a0_t1957 = (uint64_t)(1ULL);
uint64_t a0_t1958 = (uint64_t)((uint64_t)a0_t1956-(uint64_t)a0_t1957);
void *a0_p1959 = (uint8_t*)a0_t1953 + (intptr_t)a0_t1958 * (intptr_t)sizeof(a0_s1788);
a0_s1788 a0_t1959;
__builtin_memcpy(&a0_t1959,a0_p1959,sizeof(a0_t1959));
a0_s1788 a0_v1960 = a0_t1959;
uint8_t* a0_t1961 = a0_v1935;
a0_s1788 a0_t1962 = a0_v1960;
uint8_t* a0_t1963 = a0_t1962.a0_m1790;
bool a0_t1964 = a0_t1961!=a0_t1963;
bool a0_t1969 = a0_t1964;
if (!a0_t1969) {
uint64_t a0_t1965 = a0_v1936;
a0_s1788 a0_t1966 = a0_v1960;
uint64_t a0_t1967 = a0_t1966.a0_m1791;
bool a0_t1968 = a0_t1965!=a0_t1967;
a0_t1969 = a0_t1968;
}
bool a0_t1974 = a0_t1969;
if (!a0_t1974) {
uint64_t a0_t1970 = a0_v1937;
a0_s1788 a0_t1971 = a0_v1960;
uint64_t a0_t1972 = a0_t1971.a0_m1793;
bool a0_t1973 = a0_t1970!=a0_t1972;
a0_t1974 = a0_t1973;
}
if (a0_t1974) {
int32_t a0_t1978 = a0_c1105;
a0_s1938 a0_t1977;__builtin_memset(&a0_t1977,0,sizeof(a0_t1977));
a0_t1977.tag=1U;
a0_t1977.payload.v1.a0_m7331=a0_t1978;
return a0_t1977;
}
a0_s1794* a0_t1981 = a0_v1934;
void *a0_p1982 = (uint8_t*)a0_t1981 + 0ULL;
void *a0_p1983 = (uint8_t*)a0_p1982 + 8ULL;
a0_s1788 a0_t1984 = a0_v1960;
uint64_t a0_t1985 = a0_t1984.a0_m1792;
__builtin_memcpy(a0_p1983,&a0_t1985,sizeof(a0_t1985));
a0_s1794* a0_t1987 = a0_v1934;
void *a0_p1988 = (uint8_t*)a0_t1987 + 32ULL;
void *a0_p1989 = (uint8_t*)a0_p1988 + 8ULL;
uint64_t a0_t1989;
__builtin_memcpy(&a0_t1989,a0_p1989,sizeof(a0_t1989));
uint64_t a0_t1990 = (uint64_t)(1ULL);
uint64_t a0_t1991 = (uint64_t)((uint64_t)a0_t1989-(uint64_t)a0_t1990);
__builtin_memcpy(a0_p1989,&a0_t1991,sizeof(a0_t1991));
a0_unit a0_t1994 = {};
a0_s1938 a0_t1993;__builtin_memset(&a0_t1993,0,sizeof(a0_t1993));
a0_t1993.tag=0U;
a0_t1993.payload.v0.a0_m7329=a0_t1994;
return a0_t1993;
}
static a0_s1223 a0_f1996(a0_s1794* a0_v1997,uint8_t* a0_v1998,uint64_t a0_v1999,uint64_t a0_v2000,uint64_t a0_v2001) {
uint64_t a0_t2003 = a0_v2000;
uint64_t a0_t2004 = (uint64_t)(0ULL);
bool a0_t2005 = a0_t2003==a0_t2004;
if (a0_t2005) {
int32_t a0_t2009 = a0_c1099;
a0_s1223 a0_t2008;__builtin_memset(&a0_t2008,0,sizeof(a0_t2008));
a0_t2008.tag=1U;
a0_t2008.payload.v1.a0_m7373=a0_t2009;
return a0_t2008;
}
a0_s1794* a0_t2012 = a0_v1997;
void *a0_p2013 = (uint8_t*)a0_t2012 + 32ULL;
a0_s1797 a0_t2013;
__builtin_memcpy(&a0_t2013,a0_p2013,sizeof(a0_t2013));
uint64_t a0_t2014 = a0_t2013.a0_m7324;
uint64_t a0_t2015 = (uint64_t)(0ULL);
bool a0_t2016 = a0_t2014==a0_t2015;
if (a0_t2016) {
int32_t a0_t2020 = a0_c1105;
a0_s1223 a0_t2019;__builtin_memset(&a0_t2019,0,sizeof(a0_t2019));
a0_t2019.tag=1U;
a0_t2019.payload.v1.a0_m7373=a0_t2020;
return a0_t2019;
}
a0_s1794* a0_t2023 = a0_v1997;
void *a0_p2024 = (uint8_t*)a0_t2023 + 32ULL;
a0_s1797 a0_t2024;
__builtin_memcpy(&a0_t2024,a0_p2024,sizeof(a0_t2024));
uint64_t a0_t2025 = a0_t2024.a0_m7324;
uint64_t a0_t2026 = (uint64_t)(1ULL);
uint64_t a0_t2027 = (uint64_t)((uint64_t)a0_t2025-(uint64_t)a0_t2026);
uint64_t a0_v2028 = a0_t2027;
a0_s1794* a0_t2029 = a0_v1997;
void *a0_p2030 = (uint8_t*)a0_t2029 + 32ULL;
a0_s1797 a0_t2030;
__builtin_memcpy(&a0_t2030,a0_p2030,sizeof(a0_t2030));
a0_s1788* a0_t2031 = a0_t2030.a0_m7322;
uint64_t a0_t2032 = a0_v2028;
void *a0_p2033 = (uint8_t*)a0_t2031 + (intptr_t)a0_t2032 * (intptr_t)sizeof(a0_s1788);
a0_s1788 a0_t2033;
__builtin_memcpy(&a0_t2033,a0_p2033,sizeof(a0_t2033));
a0_s1788 a0_v2034 = a0_t2033;
uint8_t* a0_t2035 = a0_v1998;
a0_s1788 a0_t2036 = a0_v2034;
uint8_t* a0_t2037 = a0_t2036.a0_m1790;
bool a0_t2038 = a0_t2035!=a0_t2037;
bool a0_t2043 = a0_t2038;
if (!a0_t2043) {
uint64_t a0_t2039 = a0_v1999;
a0_s1788 a0_t2040 = a0_v2034;
uint64_t a0_t2041 = a0_t2040.a0_m1791;
bool a0_t2042 = a0_t2039!=a0_t2041;
a0_t2043 = a0_t2042;
}
bool a0_t2048 = a0_t2043;
if (!a0_t2048) {
uint64_t a0_t2044 = a0_v2001;
a0_s1788 a0_t2045 = a0_v2034;
uint64_t a0_t2046 = a0_t2045.a0_m1793;
bool a0_t2047 = a0_t2044!=a0_t2046;
a0_t2048 = a0_t2047;
}
if (a0_t2048) {
int32_t a0_t2052 = a0_c1105;
a0_s1223 a0_t2051;__builtin_memset(&a0_t2051,0,sizeof(a0_t2051));
a0_t2051.tag=1U;
a0_t2051.payload.v1.a0_m7373=a0_t2052;
return a0_t2051;
}
uint8_t* a0_t2055 = a0_v1998;
uint64_t a0_t2056 = (uint64_t)(uintptr_t)a0_t2055;
a0_s1794* a0_t2057 = a0_v1997;
void *a0_p2058 = (uint8_t*)a0_t2057 + 0ULL;
a0_s1401 a0_t2058;
__builtin_memcpy(&a0_t2058,a0_p2058,sizeof(a0_t2058));
uint8_t* a0_t2059 = a0_t2058.a0_m1403;
uint64_t a0_t2060 = (uint64_t)(uintptr_t)a0_t2059;
uint64_t a0_t2061 = (uint64_t)((uint64_t)a0_t2056-(uint64_t)a0_t2060);
uint64_t a0_v2062 = a0_t2061;
uint64_t a0_t2063 = a0_v2000;
a0_s1794* a0_t2064 = a0_v1997;
void *a0_p2065 = (uint8_t*)a0_t2064 + 0ULL;
a0_s1401 a0_t2065;
__builtin_memcpy(&a0_t2065,a0_p2065,sizeof(a0_t2065));
uint64_t a0_t2066 = a0_t2065.a0_m1405;
uint64_t a0_t2067 = a0_v2062;
uint64_t a0_t2068 = (uint64_t)((uint64_t)a0_t2066-(uint64_t)a0_t2067);
bool a0_t2069 = a0_t2063>a0_t2068;
if (a0_t2069) {
int32_t a0_t2073 = a0_c1103;
a0_s1223 a0_t2072;__builtin_memset(&a0_t2072,0,sizeof(a0_t2072));
a0_t2072.tag=1U;
a0_t2072.payload.v1.a0_m7373=a0_t2073;
return a0_t2072;
}
a0_s1794* a0_t2076 = a0_v1997;
void *a0_p2077 = (uint8_t*)a0_t2076 + 0ULL;
void *a0_p2078 = (uint8_t*)a0_p2077 + 8ULL;
uint64_t a0_t2079 = a0_v2062;
uint64_t a0_t2080 = a0_v2000;
uint64_t a0_t2081 = (uint64_t)((uint64_t)a0_t2079+(uint64_t)a0_t2080);
__builtin_memcpy(a0_p2078,&a0_t2081,sizeof(a0_t2081));
a0_s1794* a0_t2083 = a0_v1997;
void *a0_p2084 = (uint8_t*)a0_t2083 + 32ULL;
a0_s1797 a0_t2084;
__builtin_memcpy(&a0_t2084,a0_p2084,sizeof(a0_t2084));
a0_s1788* a0_t2085 = a0_t2084.a0_m7322;
uint64_t a0_t2086 = a0_v2028;
void *a0_p2087 = (uint8_t*)a0_t2085 + (intptr_t)a0_t2086 * (intptr_t)sizeof(a0_s1788);
void *a0_p2088 = (uint8_t*)a0_p2087 + 8ULL;
uint64_t a0_t2089 = a0_v2000;
__builtin_memcpy(a0_p2088,&a0_t2089,sizeof(a0_t2089));
uint8_t* a0_t2093 = a0_v1998;
a0_s1223 a0_t2092;__builtin_memset(&a0_t2092,0,sizeof(a0_t2092));
a0_t2092.tag=0U;
a0_t2092.payload.v0.a0_m7371=a0_t2093;
return a0_t2092;
}
static void a0_f5028(float* a0_v5031,a0_s4539* a0_v5033,double a0_v5034) {
uint32_t a0_t5036 = (uint32_t)(0ULL);
uint32_t a0_v5037 = a0_t5036;
while (true) {
uint32_t a0_t5038 = a0_v5037;
uint32_t a0_t5039 = a0_c5017;
bool a0_t5040 = a0_t5038<a0_t5039;
if (!a0_t5040) break;
{
uint32_t a0_t5042 = a0_v5037;
double a0_t5043 = (double)a0_t5042;
double a0_v5044 = a0_t5043;
double a0_t5045 = a0_v5034;
double a0_t5046 = (double)(0.127);
double a0_t5047 = (double)(0.024);
double a0_t5048 = a0_v5044;
double a0_t5049 = a0_t5047*a0_t5048;
double a0_t5050 = a0_t5046+a0_t5049;
double a0_t5051 = a0_t5045*a0_t5050;
a0_s4539* a0_t5052 = a0_v5033;
void *a0_p5053 = (uint8_t*)a0_t5052 + 160ULL;
uint32_t a0_t5054 = (uint32_t)(1ULL);
uint32_t a0_t5055 = a0_v5037;
uint32_t a0_t5056 = (uint32_t)((uint64_t)a0_t5054+(uint64_t)a0_t5055);
if((uint64_t)a0_t5056>=12ULL)__builtin_trap();
void *a0_p5057 = (uint8_t*)a0_p5053 + (intptr_t)a0_t5056 * (intptr_t)sizeof(double);
double a0_t5057;
__builtin_memcpy(&a0_t5057,a0_p5057,sizeof(a0_t5057));
double a0_t5058 = (double)(0.51);
double a0_t5059 = a0_t5057*a0_t5058;
double a0_t5060 = a0_t5051+a0_t5059;
double a0_v5061 = a0_t5060;
uint32_t a0_t5062 = (uint32_t)(0ULL);
uint32_t a0_v5063 = a0_t5062;
while (true) {
uint32_t a0_t5064 = a0_v5063;
uint32_t a0_t5065 = a0_c5019;
bool a0_t5066 = a0_t5064<=a0_t5065;
if (!a0_t5066) break;
{
uint32_t a0_t5068 = a0_v5063;
double a0_t5069 = (double)a0_t5068;
uint32_t a0_t5070 = a0_c5019;
double a0_t5071 = (double)a0_t5070;
double a0_t5072 = a0_t5069/a0_t5071;
double a0_v5073 = a0_t5072;
double a0_t5074 = (double)(0.16);
double a0_t5077 = (double)(5.36);
double a0_t5078 = a0_v5073;
double a0_t5079 = a0_t5077*a0_t5078;
double a0_t5080 = (double)(1.57);
double a0_t5081 = a0_t5079-a0_t5080;
double a0_t5082 = (double)(0.42);
double a0_t5085 = a0_v5061;
double a0_t5084 = sin(a0_t5085);
double a0_t5086 = a0_t5082*a0_t5084;
double a0_t5087 = a0_t5081+a0_t5086;
double a0_t5088 = a0_v5044;
double a0_t5089 = (double)(0.6);
double a0_t5090 = a0_t5088*a0_t5089;
double a0_t5091 = a0_t5087+a0_t5090;
double a0_t5076 = sin(a0_t5091);
double a0_t5092 = a0_t5074*a0_t5076;
double a0_v5093 = a0_t5092;
double a0_t5094 = (double)(0.092);
double a0_t5097 = (double)(5.8);
double a0_t5098 = a0_v5073;
double a0_t5099 = a0_t5097*a0_t5098;
double a0_t5100 = a0_v5061;
double a0_t5101 = a0_t5099+a0_t5100;
double a0_t5102 = (double)(1.1);
double a0_t5103 = a0_v5044;
double a0_t5104 = a0_t5102*a0_t5103;
double a0_t5105 = a0_t5101+a0_t5104;
double a0_t5096 = cos(a0_t5105);
double a0_t5106 = a0_t5094*a0_t5096;
double a0_v5107 = a0_t5106;
double a0_t5108 = (double)(0.046);
double a0_t5111 = (double)(8.1);
double a0_t5112 = a0_v5073;
double a0_t5113 = a0_t5111*a0_t5112;
double a0_t5114 = a0_v5044;
double a0_t5115 = (double)(0.45);
double a0_t5116 = a0_t5114*a0_t5115;
double a0_t5117 = a0_t5113-a0_t5116;
double a0_t5118 = (double)(0.74);
double a0_t5119 = a0_v5061;
double a0_t5120 = a0_t5118*a0_t5119;
double a0_t5121 = a0_t5117+a0_t5120;
a0_s4539* a0_t5122 = a0_v5033;
void *a0_p5123 = (uint8_t*)a0_t5122 + 160ULL;
int64_t a0_t5124 = (int64_t)(1ULL);
if((uint64_t)a0_t5124>=12ULL)__builtin_trap();
void *a0_p5125 = (uint8_t*)a0_p5123 + (intptr_t)a0_t5124 * (intptr_t)sizeof(double);
double a0_t5125;
__builtin_memcpy(&a0_t5125,a0_p5125,sizeof(a0_t5125));
double a0_t5126 = a0_t5121+a0_t5125;
double a0_t5110 = sin(a0_t5126);
double a0_t5127 = a0_t5108*a0_t5110;
double a0_v5128 = a0_t5127;
uint32_t a0_t5129 = (uint32_t)(2ULL);
uint32_t a0_t5130 = a0_v5037;
uint32_t a0_t5131 = a0_c5019;
uint32_t a0_t5132 = (uint32_t)(1ULL);
uint32_t a0_t5133 = (uint32_t)((uint64_t)a0_t5131+(uint64_t)a0_t5132);
uint32_t a0_t5134 = (uint32_t)((uint64_t)a0_t5130*(uint64_t)a0_t5133);
uint32_t a0_t5135 = a0_v5063;
uint32_t a0_t5136 = (uint32_t)((uint64_t)a0_t5134+(uint64_t)a0_t5135);
uint32_t a0_t5137 = (uint32_t)((uint64_t)a0_t5129*(uint64_t)a0_t5136);
uint32_t a0_v5138 = a0_t5137;
float* a0_t5139 = a0_v5031;
uint32_t a0_t5140 = a0_v5138;
void *a0_p5141 = (uint8_t*)a0_t5139 + (intptr_t)a0_t5140 * (intptr_t)sizeof(float);
double a0_t5142 = (double)(0.49);
double a0_t5143 = (double)(0.093);
double a0_t5144 = a0_v5044;
double a0_t5145 = a0_t5143*a0_t5144;
double a0_t5146 = a0_t5142+a0_t5145;
double a0_t5147 = (double)(0.036);
a0_s4539* a0_t5148 = a0_v5033;
void *a0_p5149 = (uint8_t*)a0_t5148 + 160ULL;
uint32_t a0_t5150 = a0_v5037;
uint32_t a0_t5151 = (uint32_t)(2ULL);
uint32_t a0_t5152 = (uint32_t)((uint64_t)a0_t5150+(uint64_t)a0_t5151);
if((uint64_t)a0_t5152>=12ULL)__builtin_trap();
void *a0_p5153 = (uint8_t*)a0_p5149 + (intptr_t)a0_t5152 * (intptr_t)sizeof(double);
double a0_t5153;
__builtin_memcpy(&a0_t5153,a0_p5153,sizeof(a0_t5153));
double a0_t5154 = a0_t5147*a0_t5153;
double a0_t5155 = a0_t5146+a0_t5154;
double a0_t5156 = a0_v5093;
double a0_t5157 = a0_t5155+a0_t5156;
double a0_t5158 = a0_v5107;
double a0_t5159 = a0_t5157+a0_t5158;
double a0_t5160 = a0_v5128;
double a0_t5161 = a0_t5159+a0_t5160;
float a0_t5162 = (float)a0_t5161;
__builtin_memcpy(a0_p5141,&a0_t5162,sizeof(a0_t5162));
float* a0_t5164 = a0_v5031;
uint32_t a0_t5165 = a0_v5138;
uint32_t a0_t5166 = (uint32_t)(1ULL);
uint32_t a0_t5167 = (uint32_t)((uint64_t)a0_t5165+(uint64_t)a0_t5166);
void *a0_p5168 = (uint8_t*)a0_t5164 + (intptr_t)a0_t5167 * (intptr_t)sizeof(float);
double a0_t5169 = (double)(0.151);
double a0_t5172 = (double)(6.3);
double a0_t5173 = a0_v5073;
double a0_t5174 = a0_t5172*a0_t5173;
double a0_t5175 = (double)(0.73);
double a0_t5176 = a0_v5061;
double a0_t5177 = a0_t5175*a0_t5176;
double a0_t5178 = a0_t5174+a0_t5177;
double a0_t5179 = a0_v5044;
double a0_t5180 = a0_t5178+a0_t5179;
double a0_t5171 = sin(a0_t5180);
double a0_t5181 = a0_t5169*a0_t5171;
double a0_t5182 = (double)(0.033);
a0_s4539* a0_t5183 = a0_v5033;
void *a0_p5184 = (uint8_t*)a0_t5183 + 160ULL;
uint32_t a0_t5185 = (uint32_t)(2ULL);
uint32_t a0_t5186 = a0_v5037;
uint32_t a0_t5187 = (uint32_t)((uint64_t)a0_t5185+(uint64_t)a0_t5186);
if((uint64_t)a0_t5187>=12ULL)__builtin_trap();
void *a0_p5188 = (uint8_t*)a0_p5184 + (intptr_t)a0_t5187 * (intptr_t)sizeof(double);
double a0_t5188;
__builtin_memcpy(&a0_t5188,a0_p5188,sizeof(a0_t5188));
double a0_t5189 = a0_t5182*a0_t5188;
double a0_t5190 = a0_t5181+a0_t5189;
float a0_t5191 = (float)a0_t5190;
__builtin_memcpy(a0_p5168,&a0_t5191,sizeof(a0_t5191));
void *a0_p5193 = (void*)&a0_v5063;
uint32_t a0_t5193;
__builtin_memcpy(&a0_t5193,a0_p5193,sizeof(a0_t5193));
uint32_t a0_t5194 = (uint32_t)(1ULL);
uint32_t a0_t5195 = (uint32_t)((uint64_t)a0_t5193+(uint64_t)a0_t5194);
__builtin_memcpy(a0_p5193,&a0_t5195,sizeof(a0_t5195));
}
}
void *a0_p5197 = (void*)&a0_v5037;
uint32_t a0_t5197;
__builtin_memcpy(&a0_t5197,a0_p5197,sizeof(a0_t5197));
uint32_t a0_t5198 = (uint32_t)(1ULL);
uint32_t a0_t5199 = (uint32_t)((uint64_t)a0_t5197+(uint64_t)a0_t5198);
__builtin_memcpy(a0_p5197,&a0_t5199,sizeof(a0_t5199));
}
}
}
static double a0_f5210(double a0_v5211,double a0_v5212,bool a0_v5213) {
double a0_t5215;
bool a0_t5216 = a0_v5213;
if (a0_t5216) {
double a0_t5218 = a0_c5207;
a0_t5215 = a0_t5218;goto a0_yield5215;
}
else {
{
double a0_t5222 = a0_c5205;
a0_t5215 = a0_t5222;goto a0_yield5215;
}
}
a0_yield5215:;
double a0_v5224 = a0_t5215;
double a0_t5225 = a0_v5212;
double a0_t5226 = (double)(0.0);
bool a0_t5227 = a0_t5225<a0_t5226;
bool a0_t5231 = a0_t5227;
if (!a0_t5231) {
double a0_t5228 = a0_v5211;
double a0_t5229 = a0_v5224;
bool a0_t5230 = a0_t5228<a0_t5229;
a0_t5231 = a0_t5230;
}
bool a0_t5235 = a0_t5231;
if (!a0_t5235) {
double a0_t5232 = a0_v5211;
double a0_t5233 = a0_v5212;
bool a0_t5234 = a0_t5232<a0_t5233;
a0_t5235 = a0_t5234;
}
if (a0_t5235) {
double a0_t5237 = (double)(0.0);
return a0_t5237;
}
bool a0_t5240 = a0_v5213;
bool a0_t5241 = !a0_t5240;
if (a0_t5241) {
double a0_t5243 = (double)(1.0);
return a0_t5243;
}
double a0_t5246;
double a0_t5247 = a0_v5212;
double a0_t5248 = a0_v5224;
bool a0_t5249 = a0_t5247>a0_t5248;
if (a0_t5249) {
double a0_t5251 = a0_v5212;
a0_t5246 = a0_t5251;goto a0_yield5246;
}
else {
{
double a0_t5255 = a0_v5224;
a0_t5246 = a0_t5255;goto a0_yield5246;
}
}
a0_yield5246:;
double a0_v5257 = a0_t5246;
double a0_t5260 = a0_v5211;
double a0_t5261 = a0_v5257;
double a0_t5262 = a0_t5260-a0_t5261;
double a0_t5263 = a0_c5209;
double a0_t5264 = a0_t5262/a0_t5263;
double a0_t5265 = (double)(0.0);
double a0_t5266 = (double)(1.0);
double a0_t5259 = a0_f4555(a0_t5264,a0_t5265,a0_t5266);
return a0_t5259;
}
static void a0_f5268(double* a0_v5269,double a0_v5270,double a0_v5271,double a0_v5272,double a0_v5273,bool a0_v5274) {
double a0_t5276;
bool a0_t5277 = a0_v5274;
if (a0_t5277) {
double a0_t5281 = a0_v5270;
double a0_t5282 = (double)(0.0);
double a0_t5283 = (double)(0.075);
double a0_t5280 = a0_f4555(a0_t5281,a0_t5282,a0_t5283);
a0_t5276 = a0_t5280;goto a0_yield5276;
}
else {
{
double a0_t5287 = (double)(0.0);
a0_t5276 = a0_t5287;goto a0_yield5276;
}
}
a0_yield5276:;
double a0_v5289 = a0_t5276;
double* a0_t5290 = a0_v5269;
int64_t a0_t5291 = (int64_t)(0ULL);
void *a0_p5292 = (uint8_t*)a0_t5290 + (intptr_t)a0_t5291 * (intptr_t)sizeof(double);
double a0_t5292;
__builtin_memcpy(&a0_t5292,a0_p5292,sizeof(a0_t5292));
double a0_t5293 = a0_v5289;
double a0_t5294 = a0_v5273;
double a0_t5295 = a0_t5293*a0_t5294;
double a0_t5296 = (double)(0.01);
double a0_t5297 = a0_t5295*a0_t5296;
double a0_t5298 = a0_t5292+a0_t5297;
__builtin_memcpy(a0_p5292,&a0_t5298,sizeof(a0_t5298));
double* a0_t5299 = a0_v5269;
int64_t a0_t5300 = (int64_t)(0ULL);
void *a0_p5301 = (uint8_t*)a0_t5299 + (intptr_t)a0_t5300 * (intptr_t)sizeof(double);
double a0_t5301;
__builtin_memcpy(&a0_t5301,a0_p5301,sizeof(a0_t5301));
double a0_t5302 = (double)(999990.0);
bool a0_t5303 = a0_t5301>a0_t5302;
if (a0_t5303) {
double* a0_t5305 = a0_v5269;
int64_t a0_t5306 = (int64_t)(0ULL);
void *a0_p5307 = (uint8_t*)a0_t5305 + (intptr_t)a0_t5306 * (intptr_t)sizeof(double);
double a0_t5308 = (double)(0.0);
__builtin_memcpy(a0_p5307,&a0_t5308,sizeof(a0_t5308));
}
double a0_t5311 = (double)(1.0);
double a0_t5314 = (double)(8.5);
double a0_t5315 = -a0_t5314;
double a0_t5316 = a0_v5289;
double a0_t5317 = a0_t5315*a0_t5316;
double a0_t5313 = exp(a0_t5317);
double a0_t5318 = a0_t5311-a0_t5313;
double a0_v5319 = a0_t5318;
double* a0_t5320 = a0_v5269;
int64_t a0_t5321 = (int64_t)(2ULL);
void *a0_p5322 = (uint8_t*)a0_t5320 + (intptr_t)a0_t5321 * (intptr_t)sizeof(double);
double a0_t5322;
__builtin_memcpy(&a0_t5322,a0_p5322,sizeof(a0_t5322));
double a0_t5323 = a0_v5271;
double* a0_t5324 = a0_v5269;
int64_t a0_t5325 = (int64_t)(2ULL);
void *a0_p5326 = (uint8_t*)a0_t5324 + (intptr_t)a0_t5325 * (intptr_t)sizeof(double);
double a0_t5326;
__builtin_memcpy(&a0_t5326,a0_p5326,sizeof(a0_t5326));
double a0_t5327 = a0_t5323-a0_t5326;
double a0_t5328 = a0_v5319;
double a0_t5329 = a0_t5327*a0_t5328;
double a0_t5330 = a0_t5322+a0_t5329;
__builtin_memcpy(a0_p5322,&a0_t5330,sizeof(a0_t5330));
double* a0_t5331 = a0_v5269;
int64_t a0_t5332 = (int64_t)(3ULL);
void *a0_p5333 = (uint8_t*)a0_t5331 + (intptr_t)a0_t5332 * (intptr_t)sizeof(double);
double a0_t5333;
__builtin_memcpy(&a0_t5333,a0_p5333,sizeof(a0_t5333));
double a0_t5334 = a0_v5272;
double* a0_t5335 = a0_v5269;
int64_t a0_t5336 = (int64_t)(3ULL);
void *a0_p5337 = (uint8_t*)a0_t5335 + (intptr_t)a0_t5336 * (intptr_t)sizeof(double);
double a0_t5337;
__builtin_memcpy(&a0_t5337,a0_p5337,sizeof(a0_t5337));
double a0_t5338 = a0_t5334-a0_t5337;
double a0_t5339 = a0_v5319;
double a0_t5340 = a0_t5338*a0_t5339;
double a0_t5341 = a0_t5333+a0_t5340;
__builtin_memcpy(a0_p5333,&a0_t5341,sizeof(a0_t5341));
double* a0_t5342 = a0_v5269;
int64_t a0_t5343 = (int64_t)(4ULL);
void *a0_p5344 = (uint8_t*)a0_t5342 + (intptr_t)a0_t5343 * (intptr_t)sizeof(double);
double a0_t5345;
bool a0_t5346 = a0_v5274;
if (a0_t5346) {
double* a0_t5348 = a0_v5269;
int64_t a0_t5349 = (int64_t)(4ULL);
void *a0_p5350 = (uint8_t*)a0_t5348 + (intptr_t)a0_t5349 * (intptr_t)sizeof(double);
double a0_t5350;
__builtin_memcpy(&a0_t5350,a0_p5350,sizeof(a0_t5350));
double a0_t5353 = (double)(3.4);
double a0_t5354 = -a0_t5353;
double a0_t5355 = a0_v5289;
double a0_t5356 = a0_t5354*a0_t5355;
double a0_t5352 = exp(a0_t5356);
double a0_t5357 = a0_t5350*a0_t5352;
a0_t5345 = a0_t5357;goto a0_yield5345;
}
else {
{
double a0_t5361 = (double)(0.0);
a0_t5345 = a0_t5361;goto a0_yield5345;
}
}
a0_yield5345:;
__builtin_memcpy(a0_p5344,&a0_t5345,sizeof(a0_t5345));
double* a0_t5364 = a0_v5269;
int64_t a0_t5365 = (int64_t)(7ULL);
void *a0_p5366 = (uint8_t*)a0_t5364 + (intptr_t)a0_t5365 * (intptr_t)sizeof(double);
double a0_t5367;
bool a0_t5368 = a0_v5274;
if (a0_t5368) {
double* a0_t5372 = a0_v5269;
int64_t a0_t5373 = (int64_t)(7ULL);
void *a0_p5374 = (uint8_t*)a0_t5372 + (intptr_t)a0_t5373 * (intptr_t)sizeof(double);
double a0_t5374;
__builtin_memcpy(&a0_t5374,a0_p5374,sizeof(a0_t5374));
double a0_t5375 = a0_v5289;
double a0_t5376 = (double)(0.74);
double a0_t5377 = a0_t5375/a0_t5376;
double a0_t5378 = a0_t5374+a0_t5377;
double a0_t5379 = (double)(0.0);
double a0_t5380 = (double)(1.0);
double a0_t5371 = a0_f4555(a0_t5378,a0_t5379,a0_t5380);
a0_t5367 = a0_t5371;goto a0_yield5367;
}
else {
{
double a0_t5384 = (double)(1.0);
a0_t5367 = a0_t5384;goto a0_yield5367;
}
}
a0_yield5367:;
__builtin_memcpy(a0_p5366,&a0_t5367,sizeof(a0_t5367));
}
static uint8_t a0_f6043(uint8_t a0_v6044,uint32_t a0_v6045) {
uint8_t a0_t6047 = a0_v6044;
uint32_t a0_t6048 = (uint32_t)a0_t6047;
uint32_t a0_t6049 = a0_v6045;
uint32_t a0_t6050 = (uint32_t)((uint64_t)a0_t6048+(uint64_t)a0_t6049);
uint32_t a0_v6051 = a0_t6050;
uint32_t a0_t6052 = a0_v6051;
uint32_t a0_t6053 = (uint32_t)(255ULL);
bool a0_t6054 = a0_t6052>=a0_t6053;
if (a0_t6054) {
uint8_t a0_t6056 = (uint8_t)(255ULL);
return a0_t6056;
}
uint32_t a0_t6059 = a0_v6051;
uint8_t a0_t6060 = (uint8_t)a0_t6059;
return a0_t6060;
}
static void a0_f6062(a0_s6027* a0_v6064,int32_t a0_v6065,int32_t a0_v6066,a0_s6033 a0_v6067,double a0_v6068) {
int32_t a0_t6070 = a0_v6065;
uint32_t a0_t6071 = (uint32_t)a0_t6070;
a0_s6027* a0_t6072 = a0_v6064;
void *a0_p6073 = (uint8_t*)a0_t6072 + 8ULL;
uint32_t a0_t6073;
__builtin_memcpy(&a0_t6073,a0_p6073,sizeof(a0_t6073));
bool a0_t6074 = a0_t6071>=a0_t6073;
bool a0_t6080 = a0_t6074;
if (!a0_t6080) {
int32_t a0_t6075 = a0_v6066;
uint32_t a0_t6076 = (uint32_t)a0_t6075;
a0_s6027* a0_t6077 = a0_v6064;
void *a0_p6078 = (uint8_t*)a0_t6077 + 8ULL;
uint32_t a0_t6078;
__builtin_memcpy(&a0_t6078,a0_p6078,sizeof(a0_t6078));
bool a0_t6079 = a0_t6076>=a0_t6078;
a0_t6080 = a0_t6079;
}
bool a0_t6084 = a0_t6080;
if (!a0_t6084) {
double a0_t6081 = a0_v6068;
double a0_t6082 = (double)(0.5);
bool a0_t6083 = a0_t6081<a0_t6082;
a0_t6084 = a0_t6083;
}
if (a0_t6084) {
return;
}
double a0_t6088 = (double)(2.0);
int32_t a0_t6089 = a0_v6065;
double a0_t6090 = (double)a0_t6089;
double a0_t6091 = a0_t6088*a0_t6090;
a0_s6027* a0_t6092 = a0_v6064;
void *a0_p6093 = (uint8_t*)a0_t6092 + 8ULL;
uint32_t a0_t6093;
__builtin_memcpy(&a0_t6093,a0_p6093,sizeof(a0_t6093));
double a0_t6094 = (double)a0_t6093;
double a0_t6095 = a0_t6091/a0_t6094;
double a0_t6096 = (double)(1.0);
double a0_t6097 = a0_t6095-a0_t6096;
double a0_v6098 = a0_t6097;
double a0_t6099 = (double)(2.0);
int32_t a0_t6100 = a0_v6066;
double a0_t6101 = (double)a0_t6100;
double a0_t6102 = a0_t6099*a0_t6101;
a0_s6027* a0_t6103 = a0_v6064;
void *a0_p6104 = (uint8_t*)a0_t6103 + 8ULL;
uint32_t a0_t6104;
__builtin_memcpy(&a0_t6104,a0_p6104,sizeof(a0_t6104));
double a0_t6105 = (double)a0_t6104;
double a0_t6106 = a0_t6102/a0_t6105;
double a0_t6107 = (double)(1.0);
double a0_t6108 = a0_t6106-a0_t6107;
double a0_v6109 = a0_t6108;
double a0_t6112 = (double)(0.94);
double a0_t6113 = a0_v6098;
double a0_t6114 = a0_v6098;
double a0_t6115 = a0_t6113*a0_t6114;
double a0_t6116 = a0_t6112-a0_t6115;
double a0_t6117 = a0_v6109;
double a0_t6118 = a0_v6109;
double a0_t6119 = a0_t6117*a0_t6118;
double a0_t6120 = a0_t6116-a0_t6119;
double a0_t6121 = (double)(0.53);
double a0_t6122 = a0_t6120/a0_t6121;
double a0_t6111 = a0_f4576(a0_t6122);
double a0_v6123 = a0_t6111;
double a0_t6126 = a0_v6098;
double a0_t6127 = a0_v6098;
double a0_t6128 = a0_t6126*a0_t6127;
double a0_t6129 = (double)(4.9);
double a0_t6130 = a0_t6128*a0_t6129;
double a0_t6131 = a0_v6109;
double a0_t6132 = (double)(0.406);
double a0_t6133 = a0_t6131-a0_t6132;
double a0_t6134 = a0_v6109;
double a0_t6135 = (double)(0.406);
double a0_t6136 = a0_t6134-a0_t6135;
double a0_t6137 = a0_t6133*a0_t6136;
double a0_t6138 = (double)(34.0);
double a0_t6139 = a0_t6137*a0_t6138;
double a0_t6140 = a0_t6130+a0_t6139;
double a0_t6141 = (double)(0.22);
double a0_t6142 = a0_t6140-a0_t6141;
double a0_t6143 = (double)(0.94);
double a0_t6144 = a0_t6142/a0_t6143;
double a0_t6125 = a0_f4576(a0_t6144);
double a0_v6145 = a0_t6125;
double a0_t6146 = a0_v6068;
double a0_t6147 = a0_v6123;
double a0_t6148 = a0_t6146*a0_t6147;
double a0_t6149 = (double)(0.045);
double a0_t6150 = (double)(0.955);
double a0_t6151 = a0_v6145;
double a0_t6152 = a0_t6150*a0_t6151;
double a0_t6153 = a0_t6149+a0_t6152;
double a0_t6154 = a0_t6148*a0_t6153;
double a0_v6155 = a0_t6154;
double a0_t6156 = a0_v6155;
double a0_t6157 = (double)(0.5);
bool a0_t6158 = a0_t6156<a0_t6157;
if (a0_t6158) {
return;
}
a0_s6027* a0_t6162 = a0_v6064;
void *a0_p6163 = (uint8_t*)a0_t6162 + 0ULL;
uint8_t* a0_t6163;
__builtin_memcpy(&a0_t6163,a0_p6163,sizeof(a0_t6163));
uint32_t a0_t6164 = (uint32_t)(4ULL);
int32_t a0_t6165 = a0_v6066;
uint32_t a0_t6166 = (uint32_t)a0_t6165;
a0_s6027* a0_t6167 = a0_v6064;
void *a0_p6168 = (uint8_t*)a0_t6167 + 8ULL;
uint32_t a0_t6168;
__builtin_memcpy(&a0_t6168,a0_p6168,sizeof(a0_t6168));
uint32_t a0_t6169 = (uint32_t)((uint64_t)a0_t6166*(uint64_t)a0_t6168);
int32_t a0_t6170 = a0_v6065;
uint32_t a0_t6171 = (uint32_t)a0_t6170;
uint32_t a0_t6172 = (uint32_t)((uint64_t)a0_t6169+(uint64_t)a0_t6171);
uint32_t a0_t6173 = (uint32_t)((uint64_t)a0_t6164*(uint64_t)a0_t6172);
uint8_t* a0_t6174 = a0_t6163+a0_t6173;
uint8_t* a0_v6175 = a0_t6174;
uint8_t* a0_t6176 = a0_v6175;
int64_t a0_t6177 = (int64_t)(0ULL);
void *a0_p6178 = (uint8_t*)a0_t6176 + (intptr_t)a0_t6177 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6181 = a0_v6175;
int64_t a0_t6182 = (int64_t)(0ULL);
void *a0_p6183 = (uint8_t*)a0_t6181 + (intptr_t)a0_t6182 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6183;
__builtin_memcpy(&a0_t6183,a0_p6183,sizeof(a0_t6183));
double a0_t6184 = a0_v6155;
a0_s6033 a0_t6185 = a0_v6067;
double a0_t6186 = a0_t6185.a0_m6037;
double a0_t6187 = a0_t6184*a0_t6186;
double a0_t6188 = (double)(0.5);
double a0_t6189 = a0_t6187+a0_t6188;
uint32_t a0_t6190 = (uint32_t)a0_ftou(a0_t6189,32);
uint8_t a0_t6180 = a0_f6043(a0_t6183,a0_t6190);
__builtin_memcpy(a0_p6178,&a0_t6180,sizeof(a0_t6180));
uint8_t* a0_t6192 = a0_v6175;
int64_t a0_t6193 = (int64_t)(1ULL);
void *a0_p6194 = (uint8_t*)a0_t6192 + (intptr_t)a0_t6193 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6197 = a0_v6175;
int64_t a0_t6198 = (int64_t)(1ULL);
void *a0_p6199 = (uint8_t*)a0_t6197 + (intptr_t)a0_t6198 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6199;
__builtin_memcpy(&a0_t6199,a0_p6199,sizeof(a0_t6199));
double a0_t6200 = a0_v6155;
a0_s6033 a0_t6201 = a0_v6067;
double a0_t6202 = a0_t6201.a0_m6036;
double a0_t6203 = a0_t6200*a0_t6202;
double a0_t6204 = (double)(0.5);
double a0_t6205 = a0_t6203+a0_t6204;
uint32_t a0_t6206 = (uint32_t)a0_ftou(a0_t6205,32);
uint8_t a0_t6196 = a0_f6043(a0_t6199,a0_t6206);
__builtin_memcpy(a0_p6194,&a0_t6196,sizeof(a0_t6196));
uint8_t* a0_t6208 = a0_v6175;
int64_t a0_t6209 = (int64_t)(2ULL);
void *a0_p6210 = (uint8_t*)a0_t6208 + (intptr_t)a0_t6209 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6213 = a0_v6175;
int64_t a0_t6214 = (int64_t)(2ULL);
void *a0_p6215 = (uint8_t*)a0_t6213 + (intptr_t)a0_t6214 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6215;
__builtin_memcpy(&a0_t6215,a0_p6215,sizeof(a0_t6215));
double a0_t6216 = a0_v6155;
a0_s6033 a0_t6217 = a0_v6067;
double a0_t6218 = a0_t6217.a0_m6035;
double a0_t6219 = a0_t6216*a0_t6218;
double a0_t6220 = (double)(0.5);
double a0_t6221 = a0_t6219+a0_t6220;
uint32_t a0_t6222 = (uint32_t)a0_ftou(a0_t6221,32);
uint8_t a0_t6212 = a0_f6043(a0_t6215,a0_t6222);
__builtin_memcpy(a0_p6210,&a0_t6212,sizeof(a0_t6212));
uint8_t* a0_t6224 = a0_v6175;
int64_t a0_t6225 = (int64_t)(3ULL);
void *a0_p6226 = (uint8_t*)a0_t6224 + (intptr_t)a0_t6225 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6229 = a0_v6175;
int64_t a0_t6230 = (int64_t)(3ULL);
void *a0_p6231 = (uint8_t*)a0_t6229 + (intptr_t)a0_t6230 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6231;
__builtin_memcpy(&a0_t6231,a0_p6231,sizeof(a0_t6231));
double a0_t6232 = a0_v6155;
double a0_t6233 = (double)(0.5);
double a0_t6234 = a0_t6232+a0_t6233;
uint32_t a0_t6235 = (uint32_t)a0_ftou(a0_t6234,32);
uint8_t a0_t6228 = a0_f6043(a0_t6231,a0_t6235);
__builtin_memcpy(a0_p6226,&a0_t6228,sizeof(a0_t6228));
}
static a0_s6033 a0_f6237(uint32_t a0_v6238) {
uint32_t a0_t6240 = a0_v6238;
uint32_t a0_t6241 = (uint32_t)(6ULL);
uint32_t a0_t6242 = (uint32_t)a0_udiv(a0_t6240,a0_t6241,32,1);
uint32_t a0_v6243 = a0_t6242;
uint32_t a0_t6244 = a0_v6243;
uint32_t a0_t6245 = (uint32_t)(0ULL);
bool a0_t6246 = a0_t6244==a0_t6245;
if (a0_t6246) {
double a0_t6250 = (double)(0.12);
double a0_t6252 = (double)(0.97);
double a0_t6254 = (double)(0.39);
a0_s6033 a0_t6248;
a0_t6248.a0_m6035 = a0_t6250;
a0_t6248.a0_m6036 = a0_t6252;
a0_t6248.a0_m6037 = a0_t6254;
return a0_t6248;
}
uint32_t a0_t6257 = a0_v6243;
uint32_t a0_t6258 = (uint32_t)(1ULL);
bool a0_t6259 = a0_t6257==a0_t6258;
if (a0_t6259) {
double a0_t6263 = (double)(0.08);
double a0_t6265 = (double)(0.97);
double a0_t6267 = (double)(0.68);
a0_s6033 a0_t6261;
a0_t6261.a0_m6035 = a0_t6263;
a0_t6261.a0_m6036 = a0_t6265;
a0_t6261.a0_m6037 = a0_t6267;
return a0_t6261;
}
uint32_t a0_t6270 = a0_v6243;
uint32_t a0_t6271 = (uint32_t)(2ULL);
bool a0_t6272 = a0_t6270==a0_t6271;
if (a0_t6272) {
double a0_t6276 = (double)(0.45);
double a0_t6278 = (double)(1.0);
double a0_t6280 = (double)(0.28);
a0_s6033 a0_t6274;
a0_t6274.a0_m6035 = a0_t6276;
a0_t6274.a0_m6036 = a0_t6278;
a0_t6274.a0_m6037 = a0_t6280;
return a0_t6274;
}
uint32_t a0_t6283 = a0_v6243;
uint32_t a0_t6284 = (uint32_t)(3ULL);
bool a0_t6285 = a0_t6283==a0_t6284;
if (a0_t6285) {
double a0_t6289 = (double)(0.10);
double a0_t6291 = (double)(0.91);
double a0_t6293 = (double)(0.63);
a0_s6033 a0_t6287;
a0_t6287.a0_m6035 = a0_t6289;
a0_t6287.a0_m6036 = a0_t6291;
a0_t6287.a0_m6037 = a0_t6293;
return a0_t6287;
}
uint32_t a0_t6296 = a0_v6243;
uint32_t a0_t6297 = (uint32_t)(4ULL);
bool a0_t6298 = a0_t6296==a0_t6297;
if (a0_t6298) {
double a0_t6302 = (double)(0.07);
double a0_t6304 = (double)(0.99);
double a0_t6306 = (double)(0.88);
a0_s6033 a0_t6300;
a0_t6300.a0_m6035 = a0_t6302;
a0_t6300.a0_m6036 = a0_t6304;
a0_t6300.a0_m6037 = a0_t6306;
return a0_t6300;
}
double a0_t6311 = (double)(0.03);
double a0_t6313 = (double)(0.48);
double a0_t6315 = (double)(1.0);
a0_s6033 a0_t6309;
a0_t6309.a0_m6035 = a0_t6311;
a0_t6309.a0_m6036 = a0_t6313;
a0_t6309.a0_m6037 = a0_t6315;
return a0_t6309;
}
static a0_s6038 a0_f6317(a0_s6027* a0_v6318,float* a0_v6319) {
a0_s6027* a0_t6321 = a0_v6318;
void *a0_p6322 = (uint8_t*)a0_t6321 + 8ULL;
uint32_t a0_t6322;
__builtin_memcpy(&a0_t6322,a0_p6322,sizeof(a0_t6322));
double a0_t6323 = (double)a0_t6322;
double a0_v6324 = a0_t6323;
double a0_t6327 = a0_v6324;
double a0_t6328 = (double)(0.5);
double a0_t6329 = a0_t6327*a0_t6328;
a0_s6027* a0_t6330 = a0_v6318;
void *a0_p6331 = (uint8_t*)a0_t6330 + 16ULL;
double a0_t6331;
__builtin_memcpy(&a0_t6331,a0_p6331,sizeof(a0_t6331));
float* a0_t6332 = a0_v6319;
int64_t a0_t6333 = (int64_t)(0ULL);
void *a0_p6334 = (uint8_t*)a0_t6332 + (intptr_t)a0_t6333 * (intptr_t)sizeof(float);
float a0_t6334;
__builtin_memcpy(&a0_t6334,a0_p6334,sizeof(a0_t6334));
double a0_t6335 = (double)a0_t6334;
double a0_t6336 = a0_t6331*a0_t6335;
double a0_t6337 = a0_t6329+a0_t6336;
double a0_t6339 = a0_v6324;
double a0_t6340 = (double)(0.414);
double a0_t6341 = a0_t6339*a0_t6340;
a0_s6027* a0_t6342 = a0_v6318;
void *a0_p6343 = (uint8_t*)a0_t6342 + 16ULL;
double a0_t6343;
__builtin_memcpy(&a0_t6343,a0_p6343,sizeof(a0_t6343));
float* a0_t6344 = a0_v6319;
int64_t a0_t6345 = (int64_t)(1ULL);
void *a0_p6346 = (uint8_t*)a0_t6344 + (intptr_t)a0_t6345 * (intptr_t)sizeof(float);
float a0_t6346;
__builtin_memcpy(&a0_t6346,a0_p6346,sizeof(a0_t6346));
double a0_t6347 = (double)a0_t6346;
double a0_t6348 = a0_t6343*a0_t6347;
double a0_t6349 = a0_t6341+a0_t6348;
float* a0_t6351 = a0_v6319;
int64_t a0_t6352 = (int64_t)(2ULL);
void *a0_p6353 = (uint8_t*)a0_t6351 + (intptr_t)a0_t6352 * (intptr_t)sizeof(float);
float a0_t6353;
__builtin_memcpy(&a0_t6353,a0_p6353,sizeof(a0_t6353));
double a0_t6354 = (double)a0_t6353;
a0_s6038 a0_t6325;
a0_t6325.a0_m6040 = a0_t6337;
a0_t6325.a0_m6041 = a0_t6349;
a0_t6325.a0_m6042 = a0_t6354;
return a0_t6325;
}
static a0_s6038 a0_f6356(a0_s6038 a0_v6357,a0_s6038 a0_v6358,double a0_v6359) {
a0_s6038 a0_t6363 = a0_v6357;
double a0_t6364 = a0_t6363.a0_m6040;
double a0_t6365 = a0_v6359;
a0_s6038 a0_t6366 = a0_v6358;
double a0_t6367 = a0_t6366.a0_m6040;
a0_s6038 a0_t6368 = a0_v6357;
double a0_t6369 = a0_t6368.a0_m6040;
double a0_t6370 = a0_t6367-a0_t6369;
double a0_t6371 = a0_t6365*a0_t6370;
double a0_t6372 = a0_t6364+a0_t6371;
a0_s6038 a0_t6374 = a0_v6357;
double a0_t6375 = a0_t6374.a0_m6041;
double a0_t6376 = a0_v6359;
a0_s6038 a0_t6377 = a0_v6358;
double a0_t6378 = a0_t6377.a0_m6041;
a0_s6038 a0_t6379 = a0_v6357;
double a0_t6380 = a0_t6379.a0_m6041;
double a0_t6381 = a0_t6378-a0_t6380;
double a0_t6382 = a0_t6376*a0_t6381;
double a0_t6383 = a0_t6375+a0_t6382;
a0_s6038 a0_t6385 = a0_v6357;
double a0_t6386 = a0_t6385.a0_m6042;
a0_s6038 a0_t6387 = a0_v6358;
double a0_t6388 = a0_t6387.a0_m6042;
a0_s6038 a0_t6389 = a0_v6357;
double a0_t6390 = a0_t6389.a0_m6042;
double a0_t6391 = a0_t6388-a0_t6390;
double a0_t6392 = a0_v6359;
double a0_t6393 = a0_t6391*a0_t6392;
double a0_t6394 = a0_t6386+a0_t6393;
a0_s6038 a0_t6361;
a0_t6361.a0_m6040 = a0_t6372;
a0_t6361.a0_m6041 = a0_t6383;
a0_t6361.a0_m6042 = a0_t6394;
return a0_t6361;
}
static void a0_f6396(a0_s6027* a0_v6397,a0_s6038 a0_v6398,a0_s6038 a0_v6399,a0_s6033 a0_v6400,double a0_v6401) {
a0_s6027* a0_t6403 = a0_v6397;
void *a0_p6404 = (uint8_t*)a0_t6403 + 8ULL;
uint32_t a0_t6404;
__builtin_memcpy(&a0_t6404,a0_p6404,sizeof(a0_t6404));
double a0_t6405 = (double)a0_t6404;
double a0_v6406 = a0_t6405;
a0_s6038 a0_t6407 = a0_v6398;
double a0_t6408 = a0_t6407.a0_m6040;
double a0_t6409 = (double)(2.0);
double a0_t6410 = -a0_t6409;
bool a0_t6411 = a0_t6408<a0_t6410;
bool a0_t6417 = a0_t6411;
if (a0_t6417) {
a0_s6038 a0_t6412 = a0_v6399;
double a0_t6413 = a0_t6412.a0_m6040;
double a0_t6414 = (double)(2.0);
double a0_t6415 = -a0_t6414;
bool a0_t6416 = a0_t6413<a0_t6415;
a0_t6417 = a0_t6416;
}
bool a0_t6429 = a0_t6417;
if (!a0_t6429) {
a0_s6038 a0_t6418 = a0_v6398;
double a0_t6419 = a0_t6418.a0_m6041;
double a0_t6420 = (double)(2.0);
double a0_t6421 = -a0_t6420;
bool a0_t6422 = a0_t6419<a0_t6421;
bool a0_t6428 = a0_t6422;
if (a0_t6428) {
a0_s6038 a0_t6423 = a0_v6399;
double a0_t6424 = a0_t6423.a0_m6041;
double a0_t6425 = (double)(2.0);
double a0_t6426 = -a0_t6425;
bool a0_t6427 = a0_t6424<a0_t6426;
a0_t6428 = a0_t6427;
}
a0_t6429 = a0_t6428;
}
bool a0_t6439 = a0_t6429;
if (!a0_t6439) {
a0_s6038 a0_t6430 = a0_v6398;
double a0_t6431 = a0_t6430.a0_m6040;
double a0_t6432 = a0_v6406;
bool a0_t6433 = a0_t6431>a0_t6432;
bool a0_t6438 = a0_t6433;
if (a0_t6438) {
a0_s6038 a0_t6434 = a0_v6399;
double a0_t6435 = a0_t6434.a0_m6040;
double a0_t6436 = a0_v6406;
bool a0_t6437 = a0_t6435>a0_t6436;
a0_t6438 = a0_t6437;
}
a0_t6439 = a0_t6438;
}
bool a0_t6449 = a0_t6439;
if (!a0_t6449) {
a0_s6038 a0_t6440 = a0_v6398;
double a0_t6441 = a0_t6440.a0_m6041;
double a0_t6442 = a0_v6406;
bool a0_t6443 = a0_t6441>a0_t6442;
bool a0_t6448 = a0_t6443;
if (a0_t6448) {
a0_s6038 a0_t6444 = a0_v6399;
double a0_t6445 = a0_t6444.a0_m6041;
double a0_t6446 = a0_v6406;
bool a0_t6447 = a0_t6445>a0_t6446;
a0_t6448 = a0_t6447;
}
a0_t6449 = a0_t6448;
}
if (a0_t6449) {
return;
}
a0_s6038 a0_t6453 = a0_v6399;
double a0_t6454 = a0_t6453.a0_m6040;
a0_s6038 a0_t6455 = a0_v6398;
double a0_t6456 = a0_t6455.a0_m6040;
double a0_t6457 = a0_t6454-a0_t6456;
double a0_v6458 = a0_t6457;
a0_s6038 a0_t6459 = a0_v6399;
double a0_t6460 = a0_t6459.a0_m6041;
a0_s6038 a0_t6461 = a0_v6398;
double a0_t6462 = a0_t6461.a0_m6041;
double a0_t6463 = a0_t6460-a0_t6462;
double a0_v6464 = a0_t6463;
double a0_t6467 = a0_v6458;
double a0_t6468 = a0_v6458;
double a0_t6469 = a0_t6467*a0_t6468;
double a0_t6470 = a0_v6464;
double a0_t6471 = a0_v6464;
double a0_t6472 = a0_t6470*a0_t6471;
double a0_t6473 = a0_t6469+a0_t6472;
double a0_t6466 = sqrt(a0_t6473);
double a0_v6474 = a0_t6466;
double a0_t6475 = a0_v6474;
uint32_t a0_t6476 = (uint32_t)a0_ftou(a0_t6475,32);
uint32_t a0_t6477 = (uint32_t)(1ULL);
uint32_t a0_t6478 = (uint32_t)((uint64_t)a0_t6476+(uint64_t)a0_t6477);
uint32_t a0_v6479 = a0_t6478;
double a0_t6480 = a0_v6401;
double a0_t6481 = a0_v6474;
double a0_t6482 = a0_t6480*a0_t6481;
uint32_t a0_t6483 = a0_v6479;
double a0_t6484 = (double)a0_t6483;
double a0_t6485 = a0_t6482/a0_t6484;
a0_s6027* a0_t6486 = a0_v6397;
void *a0_p6487 = (uint8_t*)a0_t6486 + 24ULL;
double a0_t6487;
__builtin_memcpy(&a0_t6487,a0_p6487,sizeof(a0_t6487));
double a0_t6488 = a0_t6485*a0_t6487;
double a0_v6489 = a0_t6488;
uint32_t a0_t6490 = (uint32_t)(0ULL);
uint32_t a0_v6491 = a0_t6490;
while (true) {
uint32_t a0_t6492 = a0_v6491;
uint32_t a0_t6493 = a0_v6479;
bool a0_t6494 = a0_t6492<a0_t6493;
if (!a0_t6494) break;
{
uint32_t a0_t6496 = a0_v6491;
double a0_t6497 = (double)a0_t6496;
double a0_t6498 = (double)(0.5);
double a0_t6499 = a0_t6497+a0_t6498;
uint32_t a0_t6500 = a0_v6479;
double a0_t6501 = (double)a0_t6500;
double a0_t6502 = a0_t6499/a0_t6501;
double a0_v6503 = a0_t6502;
a0_s6038 a0_t6506 = a0_v6398;
a0_s6038 a0_t6507 = a0_v6399;
double a0_t6508 = a0_v6503;
a0_s6038 a0_t6505 = a0_f6356(a0_t6506,a0_t6507,a0_t6508);
a0_s6038 a0_v6509 = a0_t6505;
a0_s6038 a0_t6510 = a0_v6509;
double a0_t6511 = a0_t6510.a0_m6040;
double a0_t6512 = (double)(0.0);
bool a0_t6513 = a0_t6511>=a0_t6512;
bool a0_t6518 = a0_t6513;
if (a0_t6518) {
a0_s6038 a0_t6514 = a0_v6509;
double a0_t6515 = a0_t6514.a0_m6041;
double a0_t6516 = (double)(0.0);
bool a0_t6517 = a0_t6515>=a0_t6516;
a0_t6518 = a0_t6517;
}
bool a0_t6523 = a0_t6518;
if (a0_t6523) {
a0_s6038 a0_t6519 = a0_v6509;
double a0_t6520 = a0_t6519.a0_m6040;
double a0_t6521 = a0_v6406;
bool a0_t6522 = a0_t6520<a0_t6521;
a0_t6523 = a0_t6522;
}
bool a0_t6528 = a0_t6523;
if (a0_t6528) {
a0_s6038 a0_t6524 = a0_v6509;
double a0_t6525 = a0_t6524.a0_m6041;
double a0_t6526 = a0_v6406;
bool a0_t6527 = a0_t6525<a0_t6526;
a0_t6528 = a0_t6527;
}
if (a0_t6528) {
a0_s6038 a0_t6530 = a0_v6509;
double a0_t6531 = a0_t6530.a0_m6040;
int32_t a0_t6532 = (int32_t)a0_ftos(a0_t6531,32);
int32_t a0_v6533 = a0_t6532;
a0_s6038 a0_t6534 = a0_v6509;
double a0_t6535 = a0_t6534.a0_m6041;
int32_t a0_t6536 = (int32_t)a0_ftos(a0_t6535,32);
int32_t a0_v6537 = a0_t6536;
a0_s6038 a0_t6538 = a0_v6509;
double a0_t6539 = a0_t6538.a0_m6040;
int32_t a0_t6540 = a0_v6533;
double a0_t6541 = (double)a0_t6540;
double a0_t6542 = a0_t6539-a0_t6541;
double a0_v6543 = a0_t6542;
a0_s6038 a0_t6544 = a0_v6509;
double a0_t6545 = a0_t6544.a0_m6041;
int32_t a0_t6546 = a0_v6537;
double a0_t6547 = (double)a0_t6546;
double a0_t6548 = a0_t6545-a0_t6547;
double a0_v6549 = a0_t6548;
double a0_t6550 = a0_v6489;
a0_s6038 a0_t6551 = a0_v6509;
double a0_t6552 = a0_t6551.a0_m6042;
double a0_t6553 = a0_t6550*a0_t6552;
double a0_v6554 = a0_t6553;
a0_s6027* a0_t6557 = a0_v6397;
int32_t a0_t6558 = a0_v6533;
int32_t a0_t6559 = a0_v6537;
a0_s6033 a0_t6560 = a0_v6400;
double a0_t6561 = a0_v6554;
double a0_t6562 = (double)(1.0);
double a0_t6563 = a0_v6543;
double a0_t6564 = a0_t6562-a0_t6563;
double a0_t6565 = a0_t6561*a0_t6564;
double a0_t6566 = (double)(1.0);
double a0_t6567 = a0_v6549;
double a0_t6568 = a0_t6566-a0_t6567;
double a0_t6569 = a0_t6565*a0_t6568;
a0_f6062(a0_t6557,a0_t6558,a0_t6559,a0_t6560,a0_t6569);
a0_unit a0_t6556 = {};
a0_s6027* a0_t6573 = a0_v6397;
int32_t a0_t6574 = a0_v6533;
int32_t a0_t6575 = (int32_t)(1ULL);
int32_t a0_t6576 = (int32_t)((uint64_t)a0_t6574+(uint64_t)a0_t6575);
int32_t a0_t6577 = a0_v6537;
a0_s6033 a0_t6578 = a0_v6400;
double a0_t6579 = a0_v6554;
double a0_t6580 = a0_v6543;
double a0_t6581 = a0_t6579*a0_t6580;
double a0_t6582 = (double)(1.0);
double a0_t6583 = a0_v6549;
double a0_t6584 = a0_t6582-a0_t6583;
double a0_t6585 = a0_t6581*a0_t6584;
a0_f6062(a0_t6573,a0_t6576,a0_t6577,a0_t6578,a0_t6585);
a0_unit a0_t6572 = {};
a0_s6027* a0_t6589 = a0_v6397;
int32_t a0_t6590 = a0_v6533;
int32_t a0_t6591 = a0_v6537;
int32_t a0_t6592 = (int32_t)(1ULL);
int32_t a0_t6593 = (int32_t)((uint64_t)a0_t6591+(uint64_t)a0_t6592);
a0_s6033 a0_t6594 = a0_v6400;
double a0_t6595 = a0_v6554;
double a0_t6596 = (double)(1.0);
double a0_t6597 = a0_v6543;
double a0_t6598 = a0_t6596-a0_t6597;
double a0_t6599 = a0_t6595*a0_t6598;
double a0_t6600 = a0_v6549;
double a0_t6601 = a0_t6599*a0_t6600;
a0_f6062(a0_t6589,a0_t6590,a0_t6593,a0_t6594,a0_t6601);
a0_unit a0_t6588 = {};
a0_s6027* a0_t6605 = a0_v6397;
int32_t a0_t6606 = a0_v6533;
int32_t a0_t6607 = (int32_t)(1ULL);
int32_t a0_t6608 = (int32_t)((uint64_t)a0_t6606+(uint64_t)a0_t6607);
int32_t a0_t6609 = a0_v6537;
int32_t a0_t6610 = (int32_t)(1ULL);
int32_t a0_t6611 = (int32_t)((uint64_t)a0_t6609+(uint64_t)a0_t6610);
a0_s6033 a0_t6612 = a0_v6400;
double a0_t6613 = a0_v6554;
double a0_t6614 = a0_v6543;
double a0_t6615 = a0_t6613*a0_t6614;
double a0_t6616 = a0_v6549;
double a0_t6617 = a0_t6615*a0_t6616;
a0_f6062(a0_t6605,a0_t6608,a0_t6611,a0_t6612,a0_t6617);
a0_unit a0_t6604 = {};
}
void *a0_p6620 = (void*)&a0_v6491;
uint32_t a0_t6620;
__builtin_memcpy(&a0_t6620,a0_p6620,sizeof(a0_t6620));
uint32_t a0_t6621 = (uint32_t)(1ULL);
uint32_t a0_t6622 = (uint32_t)((uint64_t)a0_t6620+(uint64_t)a0_t6621);
__builtin_memcpy(a0_p6620,&a0_t6622,sizeof(a0_t6622));
}
}
}
static void a0_f6624(a0_s6027* a0_v6625,a0_s6038 a0_v6626,double a0_v6627) {
a0_s6027* a0_t6629 = a0_v6625;
void *a0_p6630 = (uint8_t*)a0_t6629 + 24ULL;
double a0_t6630;
__builtin_memcpy(&a0_t6630,a0_p6630,sizeof(a0_t6630));
double a0_t6631 = (double)(23.0);
double a0_t6632 = a0_t6630*a0_t6631;
double a0_v6633 = a0_t6632;
double a0_t6634 = a0_v6633;
int32_t a0_t6635 = (int32_t)a0_ftos(a0_t6634,32);
int32_t a0_t6636 = (int32_t)(1ULL);
int32_t a0_t6637 = (int32_t)((uint64_t)a0_t6635+(uint64_t)a0_t6636);
int32_t a0_v6638 = a0_t6637;
int32_t a0_t6639 = a0_v6638;
int32_t a0_t6640 = (int32_t)(0ULL-(uint64_t)a0_t6639);
int32_t a0_v6641 = a0_t6640;
double a0_t6644 = (double)(0.02);
double a0_t6646 = (double)(0.38);
double a0_t6648 = (double)(1.0);
a0_s6033 a0_t6642;
a0_t6642.a0_m6035 = a0_t6644;
a0_t6642.a0_m6036 = a0_t6646;
a0_t6642.a0_m6037 = a0_t6648;
a0_s6033 a0_v6649 = a0_t6642;
double a0_t6652 = (double)(0.92);
double a0_t6654 = (double)(1.0);
double a0_t6656 = (double)(1.0);
a0_s6033 a0_t6650;
a0_t6650.a0_m6035 = a0_t6652;
a0_t6650.a0_m6036 = a0_t6654;
a0_t6650.a0_m6037 = a0_t6656;
a0_s6033 a0_v6657 = a0_t6650;
while (true) {
int32_t a0_t6658 = a0_v6641;
int32_t a0_t6659 = a0_v6638;
bool a0_t6660 = a0_t6658<=a0_t6659;
if (!a0_t6660) break;
{
int32_t a0_t6662 = a0_v6638;
int32_t a0_t6663 = (int32_t)(0ULL-(uint64_t)a0_t6662);
int32_t a0_v6664 = a0_t6663;
while (true) {
int32_t a0_t6665 = a0_v6664;
int32_t a0_t6666 = a0_v6638;
bool a0_t6667 = a0_t6665<=a0_t6666;
if (!a0_t6667) break;
{
a0_s6038 a0_t6669 = a0_v6626;
double a0_t6670 = a0_t6669.a0_m6040;
int32_t a0_t6671 = (int32_t)a0_ftos(a0_t6670,32);
int32_t a0_t6672 = a0_v6664;
int32_t a0_t6673 = (int32_t)((uint64_t)a0_t6671+(uint64_t)a0_t6672);
int32_t a0_v6674 = a0_t6673;
a0_s6038 a0_t6675 = a0_v6626;
double a0_t6676 = a0_t6675.a0_m6041;
int32_t a0_t6677 = (int32_t)a0_ftos(a0_t6676,32);
int32_t a0_t6678 = a0_v6641;
int32_t a0_t6679 = (int32_t)((uint64_t)a0_t6677+(uint64_t)a0_t6678);
int32_t a0_v6680 = a0_t6679;
int32_t a0_t6681 = a0_v6674;
double a0_t6682 = (double)a0_t6681;
a0_s6038 a0_t6683 = a0_v6626;
double a0_t6684 = a0_t6683.a0_m6040;
double a0_t6685 = a0_t6682-a0_t6684;
double a0_v6686 = a0_t6685;
int32_t a0_t6687 = a0_v6680;
double a0_t6688 = (double)a0_t6687;
a0_s6038 a0_t6689 = a0_v6626;
double a0_t6690 = a0_t6689.a0_m6041;
double a0_t6691 = a0_t6688-a0_t6690;
double a0_v6692 = a0_t6691;
double a0_t6693 = a0_v6686;
double a0_t6694 = a0_v6686;
double a0_t6695 = a0_t6693*a0_t6694;
double a0_t6696 = a0_v6692;
double a0_t6697 = a0_v6692;
double a0_t6698 = a0_t6696*a0_t6697;
double a0_t6699 = a0_t6695+a0_t6698;
double a0_t6700 = a0_v6633;
double a0_t6701 = a0_v6633;
double a0_t6702 = a0_t6700*a0_t6701;
double a0_t6703 = a0_t6699/a0_t6702;
double a0_v6704 = a0_t6703;
double a0_t6705 = a0_v6704;
double a0_t6706 = (double)(1.0);
bool a0_t6707 = a0_t6705<a0_t6706;
if (a0_t6707) {
double a0_t6709 = (double)(1.0);
double a0_t6710 = a0_v6704;
double a0_t6711 = a0_t6709-a0_t6710;
double a0_t6712 = (double)(1.0);
double a0_t6713 = (double)(38.0);
double a0_t6714 = a0_v6704;
double a0_t6715 = a0_t6713*a0_t6714;
double a0_t6716 = a0_t6712+a0_t6715;
double a0_t6717 = a0_t6711/a0_t6716;
double a0_v6718 = a0_t6717;
a0_s6027* a0_t6721 = a0_v6625;
int32_t a0_t6722 = a0_v6674;
int32_t a0_t6723 = a0_v6680;
a0_s6033 a0_t6724 = a0_v6649;
double a0_t6725 = a0_v6627;
double a0_t6726 = (double)(260.0);
double a0_t6727 = a0_t6725*a0_t6726;
double a0_t6728 = a0_v6718;
double a0_t6729 = a0_t6727*a0_t6728;
a0_f6062(a0_t6721,a0_t6722,a0_t6723,a0_t6724,a0_t6729);
a0_unit a0_t6720 = {};
double a0_t6731 = a0_v6704;
double a0_t6732 = (double)(0.016);
bool a0_t6733 = a0_t6731<a0_t6732;
if (a0_t6733) {
a0_s6027* a0_t6737 = a0_v6625;
int32_t a0_t6738 = a0_v6674;
int32_t a0_t6739 = a0_v6680;
a0_s6033 a0_t6740 = a0_v6657;
double a0_t6741 = a0_v6627;
double a0_t6742 = (double)(340.0);
double a0_t6743 = a0_t6741*a0_t6742;
double a0_t6744 = (double)(1.0);
double a0_t6745 = a0_v6704;
double a0_t6746 = (double)(0.016);
double a0_t6747 = a0_t6745/a0_t6746;
double a0_t6748 = a0_t6744-a0_t6747;
double a0_t6749 = a0_t6743*a0_t6748;
a0_f6062(a0_t6737,a0_t6738,a0_t6739,a0_t6740,a0_t6749);
a0_unit a0_t6736 = {};
}
}
void *a0_p6753 = (void*)&a0_v6664;
int32_t a0_t6753;
__builtin_memcpy(&a0_t6753,a0_p6753,sizeof(a0_t6753));
int32_t a0_t6754 = (int32_t)(1ULL);
int32_t a0_t6755 = (int32_t)((uint64_t)a0_t6753+(uint64_t)a0_t6754);
__builtin_memcpy(a0_p6753,&a0_t6755,sizeof(a0_t6755));
}
}
void *a0_p6757 = (void*)&a0_v6641;
int32_t a0_t6757;
__builtin_memcpy(&a0_t6757,a0_p6757,sizeof(a0_t6757));
int32_t a0_t6758 = (int32_t)(1ULL);
int32_t a0_t6759 = (int32_t)((uint64_t)a0_t6757+(uint64_t)a0_t6758);
__builtin_memcpy(a0_p6757,&a0_t6759,sizeof(a0_t6759));
}
}
}
static void a0_f6761(a0_s6027* a0_v6762,float* a0_v6763,uint32_t a0_v6764,double a0_v6765,uint32_t a0_v6766) {
double a0_t6768 = a0_v6765;
double a0_t6769 = (double)(0.12);
double a0_t6770 = (double)(0.023);
uint32_t a0_t6771 = a0_v6766;
uint32_t a0_t6772 = (uint32_t)(7ULL);
uint32_t a0_t6773 = (uint32_t)a0_udiv(a0_t6771,a0_t6772,32,1);
double a0_t6774 = (double)a0_t6773;
double a0_t6775 = a0_t6770*a0_t6774;
double a0_t6776 = a0_t6769+a0_t6775;
double a0_t6777 = a0_t6768*a0_t6776;
uint32_t a0_t6778 = a0_v6766;
double a0_t6779 = (double)a0_t6778;
double a0_t6780 = (double)(0.618033989);
double a0_t6781 = a0_t6779*a0_t6780;
double a0_t6782 = a0_t6777+a0_t6781;
double a0_v6783 = a0_t6782;
double a0_t6784 = a0_v6783;
double a0_t6787 = a0_v6783;
double a0_t6786 = floor(a0_t6787);
double a0_t6788 = a0_t6784-a0_t6786;
uint32_t a0_t6789 = a0_v6764;
double a0_t6790 = (double)a0_t6789;
double a0_t6791 = a0_t6788*a0_t6790;
double a0_v6792 = a0_t6791;
double a0_t6793 = a0_v6792;
uint32_t a0_t6794 = (uint32_t)a0_ftou(a0_t6793,32);
uint32_t a0_v6795 = a0_t6794;
a0_s6027* a0_t6798 = a0_v6762;
float* a0_t6799 = a0_v6763;
uint32_t a0_t6800 = (uint32_t)(3ULL);
uint32_t a0_t6801 = a0_v6795;
uint32_t a0_t6802 = (uint32_t)((uint64_t)a0_t6800*(uint64_t)a0_t6801);
float* a0_t6803 = a0_t6799+a0_t6802;
a0_s6038 a0_t6797 = a0_f6317(a0_t6798,a0_t6803);
a0_s6038 a0_v6804 = a0_t6797;
a0_s6027* a0_t6807 = a0_v6762;
float* a0_t6808 = a0_v6763;
uint32_t a0_t6809 = (uint32_t)(3ULL);
uint32_t a0_t6810 = a0_v6795;
uint32_t a0_t6811 = (uint32_t)((uint64_t)a0_t6809*(uint64_t)a0_t6810);
float* a0_t6812 = a0_t6808+a0_t6811;
int64_t a0_t6813 = (int64_t)(3ULL);
float* a0_t6814 = a0_t6812+a0_t6813;
a0_s6038 a0_t6806 = a0_f6317(a0_t6807,a0_t6814);
a0_s6038 a0_v6815 = a0_t6806;
a0_s6038 a0_t6818 = a0_v6804;
a0_s6038 a0_t6819 = a0_v6815;
double a0_t6820 = a0_v6792;
uint32_t a0_t6821 = a0_v6795;
double a0_t6822 = (double)a0_t6821;
double a0_t6823 = a0_t6820-a0_t6822;
a0_s6038 a0_t6817 = a0_f6356(a0_t6818,a0_t6819,a0_t6823);
a0_s6038 a0_v6824 = a0_t6817;
a0_s6038 a0_t6825 = a0_v6824;
a0_s6038 a0_v6826 = a0_t6825;
uint32_t a0_t6827 = a0_v6764;
uint32_t a0_t6828 = (uint32_t)(7ULL);
uint32_t a0_t6829 = (uint32_t)a0_udiv(a0_t6827,a0_t6828,32,0);
uint32_t a0_v6830 = a0_t6829;
uint32_t a0_t6831 = (uint32_t)(0ULL);
uint32_t a0_v6832 = a0_t6831;
while (true) {
uint32_t a0_t6833 = a0_v6832;
uint32_t a0_t6834 = a0_v6830;
bool a0_t6835 = a0_t6833<a0_t6834;
if (!a0_t6835) break;
{
a0_s6027* a0_t6839 = a0_v6762;
float* a0_t6840 = a0_v6763;
uint32_t a0_t6841 = (uint32_t)(3ULL);
uint32_t a0_t6842 = a0_v6795;
uint32_t a0_t6843 = (uint32_t)((uint64_t)a0_t6841*(uint64_t)a0_t6842);
float* a0_t6844 = a0_t6840+a0_t6843;
a0_s6038 a0_t6838 = a0_f6317(a0_t6839,a0_t6844);
a0_s6038 a0_v6845 = a0_t6838;
a0_s6038 a0_t6846 = a0_v6845;
double a0_t6847 = a0_t6846.a0_m6040;
a0_s6038 a0_t6848 = a0_v6826;
double a0_t6849 = a0_t6848.a0_m6040;
double a0_t6850 = a0_t6847-a0_t6849;
double a0_v6851 = a0_t6850;
a0_s6038 a0_t6852 = a0_v6845;
double a0_t6853 = a0_t6852.a0_m6041;
a0_s6038 a0_t6854 = a0_v6826;
double a0_t6855 = a0_t6854.a0_m6041;
double a0_t6856 = a0_t6853-a0_t6855;
double a0_v6857 = a0_t6856;
double a0_t6858 = a0_v6851;
double a0_t6859 = a0_v6851;
double a0_t6860 = a0_t6858*a0_t6859;
double a0_t6861 = a0_v6857;
double a0_t6862 = a0_v6857;
double a0_t6863 = a0_t6861*a0_t6862;
double a0_t6864 = a0_t6860+a0_t6863;
double a0_t6865 = (double)(0.5);
a0_s6027* a0_t6866 = a0_v6762;
void *a0_p6867 = (uint8_t*)a0_t6866 + 16ULL;
double a0_t6867;
__builtin_memcpy(&a0_t6867,a0_p6867,sizeof(a0_t6867));
double a0_t6868 = a0_t6865*a0_t6867;
a0_s6027* a0_t6869 = a0_v6762;
void *a0_p6870 = (uint8_t*)a0_t6869 + 16ULL;
double a0_t6870;
__builtin_memcpy(&a0_t6870,a0_p6870,sizeof(a0_t6870));
double a0_t6871 = a0_t6868*a0_t6870;
bool a0_t6872 = a0_t6864>a0_t6871;
if (a0_t6872) {
break;
}
double a0_t6876 = (double)(1.0);
uint32_t a0_t6877 = a0_v6832;
double a0_t6878 = (double)a0_t6877;
uint32_t a0_t6879 = a0_v6830;
double a0_t6880 = (double)a0_t6879;
double a0_t6881 = a0_t6878/a0_t6880;
double a0_t6882 = a0_t6876-a0_t6881;
double a0_v6883 = a0_t6882;
a0_s6027* a0_t6886 = a0_v6762;
a0_s6038 a0_t6887 = a0_v6826;
a0_s6038 a0_t6888 = a0_v6845;
double a0_t6891 = (double)(0.04);
double a0_t6893 = (double)(0.38);
double a0_t6895 = (double)(1.0);
a0_s6033 a0_t6889;
a0_t6889.a0_m6035 = a0_t6891;
a0_t6889.a0_m6036 = a0_t6893;
a0_t6889.a0_m6037 = a0_t6895;
double a0_t6896 = (double)(430.0);
double a0_t6897 = a0_v6883;
double a0_t6898 = a0_t6896*a0_t6897;
a0_f6396(a0_t6886,a0_t6887,a0_t6888,a0_t6889,a0_t6898);
a0_unit a0_t6885 = {};
void *a0_p6900 = (void*)&a0_v6826;
a0_s6038 a0_t6901 = a0_v6845;
__builtin_memcpy(a0_p6900,&a0_t6901,sizeof(a0_t6901));
void *a0_p6903 = (void*)&a0_v6795;
uint32_t a0_t6904;
uint32_t a0_t6905 = a0_v6795;
uint32_t a0_t6906 = (uint32_t)(0ULL);
bool a0_t6907 = a0_t6905==a0_t6906;
if (a0_t6907) {
uint32_t a0_t6909 = a0_v6764;
uint32_t a0_t6910 = (uint32_t)(1ULL);
uint32_t a0_t6911 = (uint32_t)((uint64_t)a0_t6909-(uint64_t)a0_t6910);
a0_t6904 = a0_t6911;goto a0_yield6904;
}
else {
{
uint32_t a0_t6915 = a0_v6795;
uint32_t a0_t6916 = (uint32_t)(1ULL);
uint32_t a0_t6917 = (uint32_t)((uint64_t)a0_t6915-(uint64_t)a0_t6916);
a0_t6904 = a0_t6917;goto a0_yield6904;
}
}
a0_yield6904:;
__builtin_memcpy(a0_p6903,&a0_t6904,sizeof(a0_t6904));
void *a0_p6920 = (void*)&a0_v6832;
uint32_t a0_t6920;
__builtin_memcpy(&a0_t6920,a0_p6920,sizeof(a0_t6920));
uint32_t a0_t6921 = (uint32_t)(1ULL);
uint32_t a0_t6922 = (uint32_t)((uint64_t)a0_t6920+(uint64_t)a0_t6921);
__builtin_memcpy(a0_p6920,&a0_t6922,sizeof(a0_t6922));
}
}
a0_s6027* a0_t6926 = a0_v6762;
a0_s6038 a0_t6927 = a0_v6824;
a0_s6038 a0_t6930 = a0_v6824;
double a0_t6931 = a0_t6930.a0_m6042;
double a0_t6932 = (double)(1.8);
double a0_t6933 = a0_t6931*a0_t6932;
double a0_t6934 = (double)(0.0);
double a0_t6935 = (double)(1.0);
double a0_t6929 = a0_f4555(a0_t6933,a0_t6934,a0_t6935);
a0_f6624(a0_t6926,a0_t6927,a0_t6929);
a0_unit a0_t6925 = {};
}
static int32_t a0_f6937(uint8_t* a0_v6938,uint32_t a0_v6939,double a0_v6940,double a0_v6941,uint32_t a0_v6942) {
uint8_t* a0_t6944 = a0_v6938;
uint64_t a0_t6945 = (uint64_t)(0ULL);
uint8_t* a0_t6946 = (uint8_t*)(uintptr_t)a0_t6945;
bool a0_t6947 = a0_t6944==a0_t6946;
bool a0_t6951 = a0_t6947;
if (!a0_t6951) {
uint32_t a0_t6948 = a0_v6939;
uint32_t a0_t6949 = (uint32_t)(128ULL);
bool a0_t6950 = a0_t6948<a0_t6949;
a0_t6951 = a0_t6950;
}
bool a0_t6955 = a0_t6951;
if (!a0_t6955) {
uint32_t a0_t6952 = a0_v6939;
uint32_t a0_t6953 = (uint32_t)(1536ULL);
bool a0_t6954 = a0_t6952>a0_t6953;
a0_t6955 = a0_t6954;
}
if (a0_t6955) {
int32_t a0_t6957 = (int32_t)(1ULL);
return a0_t6957;
}
uint8_t* a0_t6962 = a0_v6938;
void* a0_t6963 = (void*)a0_t6962;
int32_t a0_t6964 = (int32_t)(0ULL);
uint32_t a0_t6965 = a0_v6939;
uint32_t a0_t6966 = a0_v6939;
uint32_t a0_t6967 = (uint32_t)((uint64_t)a0_t6965*(uint64_t)a0_t6966);
uint32_t a0_t6968 = (uint32_t)(4ULL);
uint32_t a0_t6969 = (uint32_t)((uint64_t)a0_t6967*(uint64_t)a0_t6968);
uint64_t a0_t6970 = (uint64_t)a0_t6969;
void* a0_t6961 = memset(a0_t6963,a0_t6964,a0_t6970);
a0_s4539 a0_t6972;
{
uint32_t a0_t6975 = a0_v6942;
double a0_t6976 = a0_v6940;
double a0_t6977 = (double)(0.0);
double a0_t6978 = (double)(0.0);
double a0_t6979 = (double)(0.0);
a0_s4634 a0_t6974 = a0_f4971(a0_t6975,a0_t6976,a0_t6977,a0_t6978,a0_t6979);
a0_s4634 a0_v8200 = a0_t6974;
a0_s4634 a0_t8215 = a0_v8200;
uint32_t a0_t8213 = a0_t8215.tag;
uint32_t a0_t8214 = (uint32_t)(0ULL);
bool a0_t8216 = a0_t8213==a0_t8214;
if (a0_t8216) {
a0_s4634 a0_t8203 = a0_v8200;
a0_s4539 a0_t8202 = a0_t8203.payload.v0.a0_m7333;
a0_s4539 a0_v8204 = a0_t8202;
a0_s4539 a0_t6986 = a0_v8204;
a0_t6972 = a0_t6986;goto a0_yield6972;
}
{
a0_s4634 a0_t8207 = a0_v8200;
int32_t a0_t8206 = a0_t8207.payload.v1.a0_m7335;
int32_t a0_v8208 = a0_t8206;
{
int32_t a0_t6993 = a0_v8208;
return a0_t6993;
}
}
}
a0_yield6972:;
a0_s4539 a0_v6995 = a0_t6972;
double a0_t6999 = (double)(0.0);
a0_a7318 a0_t6998;
for(uint64_t a0_i6998=0;a0_i6998<12ULL;a0_i6998++){a0_t6998.data[a0_i6998]=a0_t6999;}
a0_a7318 a0_v7001 = a0_t6998;
void *a0_p7002 = (void*)&a0_v7001;
int64_t a0_t7003 = (int64_t)(10ULL);
if((uint64_t)a0_t7003>=12ULL)__builtin_trap();
void *a0_p7004 = (uint8_t*)a0_p7002 + (intptr_t)a0_t7003 * (intptr_t)sizeof(double);
double a0_t7005 = a0_v6940;
__builtin_memcpy(a0_p7004,&a0_t7005,sizeof(a0_t7005));
void *a0_p7007 = (void*)&a0_v7001;
int64_t a0_t7008 = (int64_t)(11ULL);
if((uint64_t)a0_t7008>=12ULL)__builtin_trap();
void *a0_p7009 = (uint8_t*)a0_p7007 + (intptr_t)a0_t7008 * (intptr_t)sizeof(double);
double a0_t7010 = a0_v6941;
__builtin_memcpy(a0_p7009,&a0_t7010,sizeof(a0_t7010));
float a0_t7015 = (float)(0.0);
a0_a7383 a0_t7014;
for(uint64_t a0_i7014=0;a0_i7014<18334ULL;a0_i7014++){a0_t7014.data[a0_i7014]=a0_t7015;}
a0_a7383 a0_v7017 = a0_t7014;
void *a0_p7018 = (void*)&a0_v7017;
int64_t a0_t7019 = (int64_t)(0ULL);
if((uint64_t)a0_t7019>=18334ULL)__builtin_trap();
void *a0_p7020 = (uint8_t*)a0_p7018 + (intptr_t)a0_t7019 * (intptr_t)sizeof(float);
float* a0_t7021 = a0_p7020;
float* a0_t7022 = (float*)a0_t7021;
float* a0_v7023 = a0_t7022;
uint32_t a0_t7024 = (uint32_t)(144ULL);
uint32_t a0_v7025 = a0_t7024;
uint32_t a0_t7026 = (uint32_t)(42ULL);
uint32_t a0_v7027 = a0_t7026;
float* a0_t7030 = a0_v7023;
void *a0_p7031 = (void*)&a0_v6995;
a0_s4539* a0_t7032 = a0_p7031;
a0_s4539* a0_t7033 = (a0_s4539*)a0_t7032;
void *a0_p7034 = (void*)&a0_v7001;
int64_t a0_t7035 = (int64_t)(0ULL);
if((uint64_t)a0_t7035>=12ULL)__builtin_trap();
void *a0_p7036 = (uint8_t*)a0_p7034 + (intptr_t)a0_t7035 * (intptr_t)sizeof(double);
double* a0_t7037 = a0_p7036;
double* a0_t7038 = (double*)a0_t7037;
uint32_t a0_t7039 = a0_v7025;
uint32_t a0_t7040 = a0_v7027;
a0_f5662(a0_t7030,a0_t7033,a0_t7038,a0_t7039,a0_t7040);
a0_unit a0_t7029 = {};
uint32_t a0_t7042 = a0_v6939;
double a0_t7043 = (double)a0_t7042;
double a0_v7044 = a0_t7043;
uint8_t* a0_t7047 = a0_v6938;
uint32_t a0_t7049 = a0_v6939;
double a0_t7051 = a0_v7044;
double a0_t7052 = (double)(0.220);
double a0_t7053 = a0_t7051*a0_t7052;
double a0_t7055 = a0_v7044;
double a0_t7056 = (double)(560.0);
double a0_t7057 = a0_t7055/a0_t7056;
a0_s6027 a0_t7045;
a0_t7045.a0_m6029 = a0_t7047;
a0_t7045.a0_m6030 = a0_t7049;
a0_t7045.a0_m6031 = a0_t7053;
a0_t7045.a0_m6032 = a0_t7057;
a0_s6027 a0_v7058 = a0_t7045;
void *a0_p7059 = (void*)&a0_v7058;
a0_s6027* a0_t7060 = a0_p7059;
a0_s6027* a0_t7061 = (a0_s6027*)a0_t7060;
a0_s6027* a0_v7062 = a0_t7061;
uint32_t a0_t7063 = (uint32_t)(0ULL);
uint32_t a0_v7064 = a0_t7063;
while (true) {
uint32_t a0_t7065 = a0_v7064;
uint32_t a0_t7066 = a0_v7027;
bool a0_t7067 = a0_t7065<a0_t7066;
if (!a0_t7067) break;
{
float* a0_t7069 = a0_v7023;
int64_t a0_t7070 = (int64_t)(64ULL);
float* a0_t7071 = a0_t7069+a0_t7070;
uint32_t a0_t7072 = (uint32_t)(3ULL);
uint32_t a0_t7073 = a0_v7025;
uint32_t a0_t7074 = (uint32_t)(1ULL);
uint32_t a0_t7075 = (uint32_t)((uint64_t)a0_t7073+(uint64_t)a0_t7074);
uint32_t a0_t7076 = (uint32_t)((uint64_t)a0_t7072*(uint64_t)a0_t7075);
uint32_t a0_t7077 = a0_v7064;
uint32_t a0_t7078 = (uint32_t)((uint64_t)a0_t7076*(uint64_t)a0_t7077);
float* a0_t7079 = a0_t7071+a0_t7078;
float* a0_v7080 = a0_t7079;
a0_s6027* a0_t7083 = a0_v7062;
float* a0_t7084 = a0_v7080;
a0_s6038 a0_t7082 = a0_f6317(a0_t7083,a0_t7084);
a0_s6038 a0_v7085 = a0_t7082;
uint32_t a0_t7088 = a0_v7064;
a0_s6033 a0_t7087 = a0_f6237(a0_t7088);
a0_s6033 a0_v7089 = a0_t7087;
uint32_t a0_t7090 = (uint32_t)(1ULL);
uint32_t a0_v7091 = a0_t7090;
while (true) {
uint32_t a0_t7092 = a0_v7091;
uint32_t a0_t7093 = a0_v7025;
bool a0_t7094 = a0_t7092<=a0_t7093;
if (!a0_t7094) break;
{
a0_s6027* a0_t7098 = a0_v7062;
float* a0_t7099 = a0_v7080;
uint32_t a0_t7100 = a0_v7091;
uint32_t a0_t7101 = (uint32_t)(3ULL);
uint32_t a0_t7102 = (uint32_t)((uint64_t)a0_t7100*(uint64_t)a0_t7101);
float* a0_t7103 = a0_t7099+a0_t7102;
a0_s6038 a0_t7097 = a0_f6317(a0_t7098,a0_t7103);
a0_s6038 a0_v7104 = a0_t7097;
a0_s6027* a0_t7107 = a0_v7062;
a0_s6038 a0_t7108 = a0_v7085;
a0_s6038 a0_t7109 = a0_v7104;
a0_s6033 a0_t7110 = a0_v7089;
double a0_t7111 = (double)(108.0);
double a0_t7112 = (double)(23.0);
uint32_t a0_t7113 = a0_v7064;
uint32_t a0_t7114 = (uint32_t)(4ULL);
uint32_t a0_t7115 = (uint32_t)a0_udiv(a0_t7113,a0_t7114,32,1);
double a0_t7116 = (double)a0_t7115;
double a0_t7117 = a0_t7112*a0_t7116;
double a0_t7118 = a0_t7111+a0_t7117;
a0_f6396(a0_t7107,a0_t7108,a0_t7109,a0_t7110,a0_t7118);
a0_unit a0_t7106 = {};
void *a0_p7120 = (void*)&a0_v7085;
a0_s6038 a0_t7121 = a0_v7104;
__builtin_memcpy(a0_p7120,&a0_t7121,sizeof(a0_t7121));
void *a0_p7123 = (void*)&a0_v7091;
uint32_t a0_t7123;
__builtin_memcpy(&a0_t7123,a0_p7123,sizeof(a0_t7123));
uint32_t a0_t7124 = (uint32_t)(1ULL);
uint32_t a0_t7125 = (uint32_t)((uint64_t)a0_t7123+(uint64_t)a0_t7124);
__builtin_memcpy(a0_p7123,&a0_t7125,sizeof(a0_t7125));
}
}
void *a0_p7127 = (void*)&a0_v7064;
uint32_t a0_t7127;
__builtin_memcpy(&a0_t7127,a0_p7127,sizeof(a0_t7127));
uint32_t a0_t7128 = (uint32_t)(1ULL);
uint32_t a0_t7129 = (uint32_t)((uint64_t)a0_t7127+(uint64_t)a0_t7128);
__builtin_memcpy(a0_p7127,&a0_t7129,sizeof(a0_t7129));
}
}
void *a0_p7131 = (void*)&a0_v7064;
uint32_t a0_t7132 = (uint32_t)(0ULL);
__builtin_memcpy(a0_p7131,&a0_t7132,sizeof(a0_t7132));
while (true) {
uint32_t a0_t7134 = a0_v7064;
uint32_t a0_t7135 = a0_v7027;
bool a0_t7136 = a0_t7134<a0_t7135;
if (!a0_t7136) break;
{
a0_s6027* a0_t7140 = a0_v7062;
float* a0_t7141 = a0_v7023;
int64_t a0_t7142 = (int64_t)(64ULL);
float* a0_t7143 = a0_t7141+a0_t7142;
uint32_t a0_t7144 = (uint32_t)(3ULL);
uint32_t a0_t7145 = a0_v7025;
uint32_t a0_t7146 = (uint32_t)(1ULL);
uint32_t a0_t7147 = (uint32_t)((uint64_t)a0_t7145+(uint64_t)a0_t7146);
uint32_t a0_t7148 = (uint32_t)((uint64_t)a0_t7144*(uint64_t)a0_t7147);
uint32_t a0_t7149 = a0_v7064;
uint32_t a0_t7150 = (uint32_t)((uint64_t)a0_t7148*(uint64_t)a0_t7149);
float* a0_t7151 = a0_t7143+a0_t7150;
uint32_t a0_t7152 = a0_v7025;
double a0_t7153 = a0_v6940;
uint32_t a0_t7154 = a0_v7064;
a0_f6761(a0_t7140,a0_t7151,a0_t7152,a0_t7153,a0_t7154);
a0_unit a0_t7139 = {};
void *a0_p7156 = (void*)&a0_v7064;
uint32_t a0_t7156;
__builtin_memcpy(&a0_t7156,a0_p7156,sizeof(a0_t7156));
uint32_t a0_t7157 = (uint32_t)(3ULL);
uint32_t a0_t7158 = (uint32_t)((uint64_t)a0_t7156+(uint64_t)a0_t7157);
__builtin_memcpy(a0_p7156,&a0_t7158,sizeof(a0_t7158));
}
}
int32_t a0_t7160 = (int32_t)(0ULL);
return a0_t7160;
}
static a0_s5400 a0_f5404(double a0_v5405) {
double a0_t5407 = (double)(3.0);
double a0_t5408 = a0_v5405;
double a0_t5409 = a0_t5407*a0_t5408;
uint32_t a0_t5410 = (uint32_t)a0_ftou(a0_t5409,32);
uint32_t a0_v5411 = a0_t5410;
double a0_t5412 = (double)(6.0);
double a0_t5413 = a0_v5405;
double a0_t5414 = a0_t5412*a0_t5413;
double a0_t5415 = (double)(2.0);
uint32_t a0_t5416 = a0_v5411;
double a0_t5417 = (double)a0_t5416;
double a0_t5418 = a0_t5415*a0_t5417;
double a0_t5419 = a0_t5414-a0_t5418;
double a0_v5420 = a0_t5419;
double a0_t5421;
double a0_t5422 = a0_v5420;
double a0_t5423 = (double)(1.0);
bool a0_t5424 = a0_t5422>a0_t5423;
if (a0_t5424) {
double a0_t5426 = (double)(2.0);
double a0_t5427 = a0_v5420;
double a0_t5428 = a0_t5426-a0_t5427;
a0_t5421 = a0_t5428;goto a0_yield5421;
}
else {
{
double a0_t5432 = a0_v5420;
a0_t5421 = a0_t5432;goto a0_yield5421;
}
}
a0_yield5421:;
double a0_v5434 = a0_t5421;
double a0_t5435 = (double)(0.312);
double a0_v5436 = a0_t5435;
double a0_t5437 = (double)(0.548);
double a0_t5438 = -a0_t5437;
double a0_v5439 = a0_t5438;
double a0_t5440 = a0_v5434;
double a0_t5441 = (double)(0.41);
bool a0_t5442 = a0_t5440<a0_t5441;
if (a0_t5442) {
double a0_t5444 = a0_c4538;
double a0_t5445 = (double)(0.25);
double a0_t5446 = a0_t5444*a0_t5445;
double a0_t5447 = a0_v5434;
double a0_t5448 = a0_t5446*a0_t5447;
double a0_t5449 = (double)(0.41);
double a0_t5450 = a0_t5448/a0_t5449;
double a0_v5451 = a0_t5450;
void *a0_p5452 = (void*)&a0_v5436;
double a0_t5453 = (double)(0.312);
double a0_t5456 = a0_v5451;
double a0_t5455 = sin(a0_t5456);
double a0_t5457 = a0_t5453*a0_t5455;
__builtin_memcpy(a0_p5452,&a0_t5457,sizeof(a0_t5457));
void *a0_p5459 = (void*)&a0_v5439;
double a0_t5459;
__builtin_memcpy(&a0_t5459,a0_p5459,sizeof(a0_t5459));
double a0_t5460 = (double)(0.312);
double a0_t5463 = a0_v5451;
double a0_t5462 = cos(a0_t5463);
double a0_t5464 = a0_t5460*a0_t5462;
double a0_t5465 = a0_t5459-a0_t5464;
__builtin_memcpy(a0_p5459,&a0_t5465,sizeof(a0_t5465));
}
else {
double a0_t5467 = a0_v5434;
double a0_t5468 = (double)(0.92);
bool a0_t5469 = a0_t5467<a0_t5468;
if (a0_t5469) {
void *a0_p5471 = (void*)&a0_v5439;
double a0_t5471;
__builtin_memcpy(&a0_t5471,a0_p5471,sizeof(a0_t5471));
double a0_t5472 = (double)(0.618);
double a0_t5473 = a0_v5434;
double a0_t5474 = (double)(0.41);
double a0_t5475 = a0_t5473-a0_t5474;
double a0_t5476 = a0_t5472*a0_t5475;
double a0_t5477 = (double)(0.51);
double a0_t5478 = a0_t5476/a0_t5477;
double a0_t5479 = a0_t5471+a0_t5478;
__builtin_memcpy(a0_p5471,&a0_t5479,sizeof(a0_t5479));
}
else {
{
double a0_t5482 = a0_v5434;
double a0_t5483 = (double)(0.92);
double a0_t5484 = a0_t5482-a0_t5483;
double a0_t5485 = (double)(0.08);
double a0_t5486 = a0_t5484/a0_t5485;
double a0_v5487 = a0_t5486;
void *a0_p5488 = (void*)&a0_v5436;
double a0_t5488;
__builtin_memcpy(&a0_t5488,a0_p5488,sizeof(a0_t5488));
double a0_t5489 = (double)(0.0954);
double a0_t5490 = a0_v5487;
double a0_t5491 = a0_t5489*a0_t5490;
double a0_t5492 = a0_v5487;
double a0_t5493 = a0_t5491*a0_t5492;
double a0_t5494 = a0_t5488-a0_t5493;
__builtin_memcpy(a0_p5488,&a0_t5494,sizeof(a0_t5494));
void *a0_p5495 = (void*)&a0_v5439;
double a0_t5496 = (double)(0.07);
double a0_t5497 = (double)(0.2202);
double a0_t5498 = a0_v5487;
double a0_t5499 = a0_t5497*a0_t5498;
double a0_t5500 = a0_t5496+a0_t5499;
double a0_t5501 = (double)(0.05505);
double a0_t5502 = a0_v5487;
double a0_t5503 = a0_t5501*a0_t5502;
double a0_t5504 = a0_v5487;
double a0_t5505 = a0_t5503*a0_t5504;
double a0_t5506 = a0_t5500-a0_t5505;
__builtin_memcpy(a0_p5495,&a0_t5506,sizeof(a0_t5506));
}
}
}
double a0_t5508 = a0_v5420;
double a0_t5509 = (double)(1.0);
bool a0_t5510 = a0_t5508>a0_t5509;
if (a0_t5510) {
double a0_t5512 = a0_v5436;
double a0_v5513 = a0_t5512;
void *a0_p5514 = (void*)&a0_v5436;
double a0_t5515 = (double)(0.5);
double a0_t5516 = a0_v5513;
double a0_t5517 = a0_t5515*a0_t5516;
double a0_t5518 = (double)(0.866025403784);
double a0_t5519 = a0_v5439;
double a0_t5520 = a0_t5518*a0_t5519;
double a0_t5521 = a0_t5517+a0_t5520;
__builtin_memcpy(a0_p5514,&a0_t5521,sizeof(a0_t5521));
void *a0_p5523 = (void*)&a0_v5439;
double a0_t5524 = (double)(0.866025403784);
double a0_t5525 = a0_v5513;
double a0_t5526 = a0_t5524*a0_t5525;
double a0_t5527 = (double)(0.5);
double a0_t5528 = a0_v5439;
double a0_t5529 = a0_t5527*a0_t5528;
double a0_t5530 = a0_t5526-a0_t5529;
__builtin_memcpy(a0_p5523,&a0_t5530,sizeof(a0_t5530));
}
double a0_t5533 = a0_c4538;
double a0_t5534 = -a0_t5533;
uint32_t a0_t5535 = a0_v5411;
double a0_t5536 = (double)a0_t5535;
double a0_t5537 = a0_t5534*a0_t5536;
double a0_t5538 = (double)(3.0);
double a0_t5539 = a0_t5537/a0_t5538;
double a0_v5540 = a0_t5539;
double a0_t5543 = a0_v5436;
double a0_t5546 = a0_v5540;
double a0_t5545 = cos(a0_t5546);
double a0_t5547 = a0_t5543*a0_t5545;
double a0_t5548 = a0_v5439;
double a0_t5551 = a0_v5540;
double a0_t5550 = sin(a0_t5551);
double a0_t5552 = a0_t5548*a0_t5550;
double a0_t5553 = a0_t5547-a0_t5552;
double a0_t5555 = a0_v5439;
double a0_t5558 = a0_v5540;
double a0_t5557 = cos(a0_t5558);
double a0_t5559 = a0_t5555*a0_t5557;
double a0_t5560 = a0_v5436;
double a0_t5563 = a0_v5540;
double a0_t5562 = sin(a0_t5563);
double a0_t5564 = a0_t5560*a0_t5562;
double a0_t5565 = a0_t5559+a0_t5564;
a0_s5400 a0_t5541;
a0_t5541.a0_m5402 = a0_t5553;
a0_t5541.a0_m5403 = a0_t5565;
return a0_t5541;
}
static a0_s5392 a0_f5567(void) {
double a0_t5572 = (double)(0.0);
a0_a7314 a0_t5571;
for(uint64_t a0_i5571=0;a0_i5571<31ULL;a0_i5571++){a0_t5571.data[a0_i5571]=a0_t5572;}
double a0_t5576 = (double)(0.0);
a0_a7314 a0_t5575;
for(uint64_t a0_i5575=0;a0_i5575<31ULL;a0_i5575++){a0_t5575.data[a0_i5575]=a0_t5576;}
a0_s5392 a0_t5569;
a0_t5569.a0_m5396 = a0_t5571;
a0_t5569.a0_m5399 = a0_t5575;
a0_s5392 a0_v5578 = a0_t5569;
uint32_t a0_t5579 = (uint32_t)(0ULL);
uint32_t a0_v5580 = a0_t5579;
while (true) {
uint32_t a0_t5581 = a0_v5580;
uint32_t a0_t5582 = (uint32_t)(144ULL);
bool a0_t5583 = a0_t5581<a0_t5582;
if (!a0_t5583) break;
{
uint32_t a0_t5585 = a0_v5580;
double a0_t5586 = (double)a0_t5585;
double a0_t5587 = (double)(144.0);
double a0_t5588 = a0_t5586/a0_t5587;
double a0_v5589 = a0_t5588;
double a0_t5592 = a0_v5589;
a0_s5400 a0_t5591 = a0_f5404(a0_t5592);
a0_s5400 a0_v5593 = a0_t5591;
int32_t a0_t5594 = (int32_t)(13ULL);
int32_t a0_t5595 = (int32_t)(0ULL-(uint64_t)a0_t5594);
int32_t a0_v5596 = a0_t5595;
while (true) {
int32_t a0_t5597 = a0_v5596;
int32_t a0_t5598 = (int32_t)(14ULL);
bool a0_t5599 = a0_t5597<=a0_t5598;
if (!a0_t5599) break;
{
double a0_t5601 = a0_c4538;
int32_t a0_t5602 = a0_v5596;
double a0_t5603 = (double)a0_t5602;
double a0_t5604 = a0_t5601*a0_t5603;
double a0_t5605 = a0_v5589;
double a0_t5606 = a0_t5604*a0_t5605;
double a0_v5607 = a0_t5606;
void *a0_p5608 = (void*)&a0_v5578;
void *a0_p5609 = (uint8_t*)a0_p5608 + 0ULL;
int32_t a0_t5610 = a0_v5596;
int32_t a0_t5611 = (int32_t)(15ULL);
int32_t a0_t5612 = (int32_t)((uint64_t)a0_t5610+(uint64_t)a0_t5611);
if((uint64_t)a0_t5612>=31ULL)__builtin_trap();
void *a0_p5613 = (uint8_t*)a0_p5609 + (intptr_t)a0_t5612 * (intptr_t)sizeof(double);
double a0_t5613;
__builtin_memcpy(&a0_t5613,a0_p5613,sizeof(a0_t5613));
a0_s5400 a0_t5614 = a0_v5593;
double a0_t5615 = a0_t5614.a0_m5402;
double a0_t5618 = a0_v5607;
double a0_t5617 = cos(a0_t5618);
double a0_t5619 = a0_t5615*a0_t5617;
a0_s5400 a0_t5620 = a0_v5593;
double a0_t5621 = a0_t5620.a0_m5403;
double a0_t5624 = a0_v5607;
double a0_t5623 = sin(a0_t5624);
double a0_t5625 = a0_t5621*a0_t5623;
double a0_t5626 = a0_t5619+a0_t5625;
double a0_t5627 = (double)(144.0);
double a0_t5628 = a0_t5626/a0_t5627;
double a0_t5629 = a0_t5613+a0_t5628;
__builtin_memcpy(a0_p5613,&a0_t5629,sizeof(a0_t5629));
void *a0_p5630 = (void*)&a0_v5578;
void *a0_p5631 = (uint8_t*)a0_p5630 + 248ULL;
int32_t a0_t5632 = a0_v5596;
int32_t a0_t5633 = (int32_t)(15ULL);
int32_t a0_t5634 = (int32_t)((uint64_t)a0_t5632+(uint64_t)a0_t5633);
if((uint64_t)a0_t5634>=31ULL)__builtin_trap();
void *a0_p5635 = (uint8_t*)a0_p5631 + (intptr_t)a0_t5634 * (intptr_t)sizeof(double);
double a0_t5635;
__builtin_memcpy(&a0_t5635,a0_p5635,sizeof(a0_t5635));
a0_s5400 a0_t5636 = a0_v5593;
double a0_t5637 = a0_t5636.a0_m5403;
double a0_t5640 = a0_v5607;
double a0_t5639 = cos(a0_t5640);
double a0_t5641 = a0_t5637*a0_t5639;
a0_s5400 a0_t5642 = a0_v5593;
double a0_t5643 = a0_t5642.a0_m5402;
double a0_t5646 = a0_v5607;
double a0_t5645 = sin(a0_t5646);
double a0_t5647 = a0_t5643*a0_t5645;
double a0_t5648 = a0_t5641-a0_t5647;
double a0_t5649 = (double)(144.0);
double a0_t5650 = a0_t5648/a0_t5649;
double a0_t5651 = a0_t5635+a0_t5650;
__builtin_memcpy(a0_p5635,&a0_t5651,sizeof(a0_t5651));
void *a0_p5652 = (void*)&a0_v5596;
int32_t a0_t5652;
__builtin_memcpy(&a0_t5652,a0_p5652,sizeof(a0_t5652));
int32_t a0_t5653 = (int32_t)(3ULL);
int32_t a0_t5654 = (int32_t)((uint64_t)a0_t5652+(uint64_t)a0_t5653);
__builtin_memcpy(a0_p5652,&a0_t5654,sizeof(a0_t5654));
}
}
void *a0_p5656 = (void*)&a0_v5580;
uint32_t a0_t5656;
__builtin_memcpy(&a0_t5656,a0_p5656,sizeof(a0_t5656));
uint32_t a0_t5657 = (uint32_t)(1ULL);
uint32_t a0_t5658 = (uint32_t)((uint64_t)a0_t5656+(uint64_t)a0_t5657);
__builtin_memcpy(a0_p5656,&a0_t5658,sizeof(a0_t5658));
}
}
a0_s5392 a0_t5660 = a0_v5578;
return a0_t5660;
}
static void a0_f5662(float* a0_v5663,a0_s4539* a0_v5664,double* a0_v5665,uint32_t a0_v5666,uint32_t a0_v5667) {
a0_s5392 a0_t5670 = a0_f5567();
a0_s5392 a0_v5671 = a0_t5670;
double* a0_t5672 = a0_v5665;
int64_t a0_t5673 = (int64_t)(10ULL);
void *a0_p5674 = (uint8_t*)a0_t5672 + (intptr_t)a0_t5673 * (intptr_t)sizeof(double);
double a0_t5674;
__builtin_memcpy(&a0_t5674,a0_p5674,sizeof(a0_t5674));
double a0_v5675 = a0_t5674;
double* a0_t5676 = a0_v5665;
int64_t a0_t5677 = (int64_t)(11ULL);
void *a0_p5678 = (uint8_t*)a0_t5676 + (intptr_t)a0_t5677 * (intptr_t)sizeof(double);
double a0_t5678;
__builtin_memcpy(&a0_t5678,a0_p5678,sizeof(a0_t5678));
double a0_v5679 = a0_t5678;
uint32_t a0_t5680 = (uint32_t)(0ULL);
uint32_t a0_v5681 = a0_t5680;
while (true) {
uint32_t a0_t5682 = a0_v5681;
uint32_t a0_t5683 = a0_v5667;
bool a0_t5684 = a0_t5682<a0_t5683;
if (!a0_t5684) break;
{
uint32_t a0_t5686 = a0_v5681;
double a0_t5687 = (double)a0_t5686;
uint32_t a0_t5688 = a0_v5667;
double a0_t5689 = (double)a0_t5688;
double a0_t5690 = a0_t5687/a0_t5689;
double a0_v5691 = a0_t5690;
double a0_t5692 = a0_c4538;
double a0_t5693 = a0_v5691;
double a0_t5694 = a0_t5692*a0_t5693;
double a0_v5695 = a0_t5694;
a0_s4539* a0_t5696 = a0_v5664;
void *a0_p5697 = (uint8_t*)a0_t5696 + 160ULL;
uint32_t a0_t5698 = a0_v5681;
uint32_t a0_t5699 = (uint32_t)(12ULL);
uint32_t a0_t5700 = (uint32_t)a0_udiv(a0_t5698,a0_t5699,32,1);
if((uint64_t)a0_t5700>=12ULL)__builtin_trap();
void *a0_p5701 = (uint8_t*)a0_p5697 + (intptr_t)a0_t5700 * (intptr_t)sizeof(double);
double a0_t5701;
__builtin_memcpy(&a0_t5701,a0_p5701,sizeof(a0_t5701));
double a0_v5702 = a0_t5701;
uint32_t a0_t5703 = (uint32_t)(0ULL);
uint32_t a0_v5704 = a0_t5703;
while (true) {
uint32_t a0_t5705 = a0_v5704;
uint32_t a0_t5706 = a0_v5666;
bool a0_t5707 = a0_t5705<=a0_t5706;
if (!a0_t5707) break;
{
uint32_t a0_t5709 = a0_v5704;
double a0_t5710 = (double)a0_t5709;
uint32_t a0_t5711 = a0_v5666;
double a0_t5712 = (double)a0_t5711;
double a0_t5713 = a0_t5710/a0_t5712;
double a0_v5714 = a0_t5713;
double a0_t5717 = a0_v5675;
double a0_t5718 = (double)(0.21);
double a0_t5719 = (double)(1.0);
double a0_t5720 = a0_v5714;
double a0_t5721 = a0_t5719-a0_t5720;
double a0_t5722 = a0_t5718*a0_t5721;
double a0_t5723 = a0_t5717-a0_t5722;
double a0_t5724 = (double)(0.12);
double a0_t5725 = a0_v5691;
double a0_t5726 = a0_t5724*a0_t5725;
double a0_t5727 = a0_t5723-a0_t5726;
double a0_t5728 = (double)(0.86);
double a0_t5729 = a0_t5727/a0_t5728;
double a0_t5716 = a0_f4576(a0_t5729);
double a0_v5730 = a0_t5716;
double a0_t5733 = a0_v5679;
double a0_t5734 = (double)(0.11);
double a0_t5735 = a0_v5691;
double a0_t5736 = a0_t5734*a0_t5735;
double a0_t5737 = a0_t5733-a0_t5736;
double a0_t5738 = (double)(0.19);
double a0_t5739 = (double)(1.0);
double a0_t5740 = a0_v5714;
double a0_t5741 = a0_t5739-a0_t5740;
double a0_t5742 = a0_t5738*a0_t5741;
double a0_t5743 = a0_t5737-a0_t5742;
double a0_t5744 = (double)(0.70);
double a0_t5745 = a0_t5743/a0_t5744;
double a0_t5732 = a0_f4576(a0_t5745);
double a0_v5746 = a0_t5732;
double a0_t5747 = (double)(1.0);
double a0_t5748 = a0_v5730;
double a0_t5749 = a0_t5747-a0_t5748;
double a0_t5750 = (double)(1.0);
double a0_t5751 = (double)(0.48);
double a0_t5752 = (double)(1.0);
double a0_t5753 = a0_v5714;
double a0_t5754 = a0_t5752-a0_t5753;
double a0_t5755 = a0_t5751*a0_t5754;
double a0_t5756 = a0_t5750+a0_t5755;
double a0_t5757 = a0_t5749*a0_t5756;
double a0_v5758 = a0_t5757;
double a0_t5759 = a0_c4538;
double a0_t5760 = a0_v5714;
double a0_t5761 = a0_t5759*a0_t5760;
double a0_t5762 = a0_v5675;
double a0_t5763 = (double)(0.42);
double a0_t5764 = a0_t5762*a0_t5763;
double a0_t5765 = a0_t5761+a0_t5764;
double a0_t5766 = (double)(0.014);
double a0_t5767 = a0_v5702;
double a0_t5768 = a0_t5766*a0_t5767;
double a0_t5769 = a0_t5765+a0_t5768;
double a0_t5770 = a0_v5695;
double a0_t5771 = a0_v5758;
double a0_t5772 = a0_t5770*a0_t5771;
double a0_t5773 = (double)(0.83);
double a0_t5774 = a0_t5772*a0_t5773;
double a0_t5775 = a0_t5769+a0_t5774;
double a0_v5776 = a0_t5775;
double a0_t5777 = (double)(0.0);
double a0_v5778 = a0_t5777;
double a0_t5779 = (double)(0.0);
double a0_v5780 = a0_t5779;
int32_t a0_t5781 = (int32_t)(13ULL);
int32_t a0_t5782 = (int32_t)(0ULL-(uint64_t)a0_t5781);
int32_t a0_v5783 = a0_t5782;
while (true) {
int32_t a0_t5784 = a0_v5783;
int32_t a0_t5785 = (int32_t)(14ULL);
bool a0_t5786 = a0_t5784<=a0_t5785;
if (!a0_t5786) break;
{
int32_t a0_t5788 = a0_v5783;
double a0_t5789 = (double)a0_t5788;
double a0_t5790 = a0_v5776;
double a0_t5791 = a0_t5789*a0_t5790;
double a0_v5792 = a0_t5791;
double a0_t5793;
int32_t a0_t5794 = a0_v5783;
int32_t a0_t5795 = (int32_t)(2ULL);
bool a0_t5796 = a0_t5794==a0_t5795;
if (a0_t5796) {
double a0_t5798 = (double)(1.0);
a0_t5793 = a0_t5798;goto a0_yield5793;
}
else {
{
double a0_t5802 = a0_v5730;
a0_t5793 = a0_t5802;goto a0_yield5793;
}
}
a0_yield5793:;
double a0_v5804 = a0_t5793;
void *a0_p5805 = (void*)&a0_v5778;
double a0_t5805;
__builtin_memcpy(&a0_t5805,a0_p5805,sizeof(a0_t5805));
double a0_t5806 = a0_v5804;
void *a0_p5807 = (void*)&a0_v5671;
void *a0_p5808 = (uint8_t*)a0_p5807 + 0ULL;
int32_t a0_t5809 = a0_v5783;
int32_t a0_t5810 = (int32_t)(15ULL);
int32_t a0_t5811 = (int32_t)((uint64_t)a0_t5809+(uint64_t)a0_t5810);
if((uint64_t)a0_t5811>=31ULL)__builtin_trap();
void *a0_p5812 = (uint8_t*)a0_p5808 + (intptr_t)a0_t5811 * (intptr_t)sizeof(double);
double a0_t5812;
__builtin_memcpy(&a0_t5812,a0_p5812,sizeof(a0_t5812));
double a0_t5815 = a0_v5792;
double a0_t5814 = cos(a0_t5815);
double a0_t5816 = a0_t5812*a0_t5814;
void *a0_p5817 = (void*)&a0_v5671;
void *a0_p5818 = (uint8_t*)a0_p5817 + 248ULL;
int32_t a0_t5819 = a0_v5783;
int32_t a0_t5820 = (int32_t)(15ULL);
int32_t a0_t5821 = (int32_t)((uint64_t)a0_t5819+(uint64_t)a0_t5820);
if((uint64_t)a0_t5821>=31ULL)__builtin_trap();
void *a0_p5822 = (uint8_t*)a0_p5818 + (intptr_t)a0_t5821 * (intptr_t)sizeof(double);
double a0_t5822;
__builtin_memcpy(&a0_t5822,a0_p5822,sizeof(a0_t5822));
double a0_t5825 = a0_v5792;
double a0_t5824 = sin(a0_t5825);
double a0_t5826 = a0_t5822*a0_t5824;
double a0_t5827 = a0_t5816-a0_t5826;
double a0_t5828 = a0_t5806*a0_t5827;
double a0_t5829 = a0_t5805+a0_t5828;
__builtin_memcpy(a0_p5805,&a0_t5829,sizeof(a0_t5829));
void *a0_p5830 = (void*)&a0_v5780;
double a0_t5830;
__builtin_memcpy(&a0_t5830,a0_p5830,sizeof(a0_t5830));
double a0_t5831 = a0_v5804;
void *a0_p5832 = (void*)&a0_v5671;
void *a0_p5833 = (uint8_t*)a0_p5832 + 0ULL;
int32_t a0_t5834 = a0_v5783;
int32_t a0_t5835 = (int32_t)(15ULL);
int32_t a0_t5836 = (int32_t)((uint64_t)a0_t5834+(uint64_t)a0_t5835);
if((uint64_t)a0_t5836>=31ULL)__builtin_trap();
void *a0_p5837 = (uint8_t*)a0_p5833 + (intptr_t)a0_t5836 * (intptr_t)sizeof(double);
double a0_t5837;
__builtin_memcpy(&a0_t5837,a0_p5837,sizeof(a0_t5837));
double a0_t5840 = a0_v5792;
double a0_t5839 = sin(a0_t5840);
double a0_t5841 = a0_t5837*a0_t5839;
void *a0_p5842 = (void*)&a0_v5671;
void *a0_p5843 = (uint8_t*)a0_p5842 + 248ULL;
int32_t a0_t5844 = a0_v5783;
int32_t a0_t5845 = (int32_t)(15ULL);
int32_t a0_t5846 = (int32_t)((uint64_t)a0_t5844+(uint64_t)a0_t5845);
if((uint64_t)a0_t5846>=31ULL)__builtin_trap();
void *a0_p5847 = (uint8_t*)a0_p5843 + (intptr_t)a0_t5846 * (intptr_t)sizeof(double);
double a0_t5847;
__builtin_memcpy(&a0_t5847,a0_p5847,sizeof(a0_t5847));
double a0_t5850 = a0_v5792;
double a0_t5849 = cos(a0_t5850);
double a0_t5851 = a0_t5847*a0_t5849;
double a0_t5852 = a0_t5841+a0_t5851;
double a0_t5853 = a0_t5831*a0_t5852;
double a0_t5854 = a0_t5830+a0_t5853;
__builtin_memcpy(a0_p5830,&a0_t5854,sizeof(a0_t5854));
void *a0_p5855 = (void*)&a0_v5783;
int32_t a0_t5855;
__builtin_memcpy(&a0_t5855,a0_p5855,sizeof(a0_t5855));
int32_t a0_t5856 = (int32_t)(3ULL);
int32_t a0_t5857 = (int32_t)((uint64_t)a0_t5855+(uint64_t)a0_t5856);
__builtin_memcpy(a0_p5855,&a0_t5857,sizeof(a0_t5857));
}
}
double a0_t5859 = (double)(0.092);
double a0_t5860 = (double)(0.014);
double a0_t5861 = a0_v5702;
double a0_t5862 = a0_t5860*a0_t5861;
double a0_t5863 = a0_t5859+a0_t5862;
double a0_v5864 = a0_t5863;
void *a0_p5865 = (void*)&a0_v5778;
double a0_t5865;
__builtin_memcpy(&a0_t5865,a0_p5865,sizeof(a0_t5865));
double a0_t5866 = a0_v5864;
double a0_t5869 = a0_v5695;
double a0_t5870 = (double)(3.0);
double a0_t5871 = a0_v5776;
double a0_t5872 = a0_t5870*a0_t5871;
double a0_t5873 = a0_t5869+a0_t5872;
double a0_t5874 = a0_v5675;
double a0_t5875 = a0_t5873+a0_t5874;
double a0_t5868 = cos(a0_t5875);
double a0_t5876 = a0_t5866*a0_t5868;
double a0_t5877 = a0_t5865+a0_t5876;
__builtin_memcpy(a0_p5865,&a0_t5877,sizeof(a0_t5877));
void *a0_p5878 = (void*)&a0_v5780;
double a0_t5878;
__builtin_memcpy(&a0_t5878,a0_p5878,sizeof(a0_t5878));
double a0_t5879 = a0_v5864;
double a0_t5882 = a0_v5695;
double a0_t5883 = (double)(3.0);
double a0_t5884 = a0_v5776;
double a0_t5885 = a0_t5883*a0_t5884;
double a0_t5886 = a0_t5882+a0_t5885;
double a0_t5887 = a0_v5675;
double a0_t5888 = a0_t5886+a0_t5887;
double a0_t5881 = sin(a0_t5888);
double a0_t5889 = a0_t5879*a0_t5881;
double a0_t5890 = a0_t5878+a0_t5889;
__builtin_memcpy(a0_p5878,&a0_t5890,sizeof(a0_t5890));
double a0_t5891 = (double)(0.044);
a0_s4539* a0_t5892 = a0_v5664;
void *a0_p5893 = (uint8_t*)a0_t5892 + 160ULL;
int64_t a0_t5894 = (int64_t)(7ULL);
if((uint64_t)a0_t5894>=12ULL)__builtin_trap();
void *a0_p5895 = (uint8_t*)a0_p5893 + (intptr_t)a0_t5894 * (intptr_t)sizeof(double);
double a0_t5895;
__builtin_memcpy(&a0_t5895,a0_p5895,sizeof(a0_t5895));
double a0_t5896 = a0_t5891*a0_t5895;
double a0_t5897 = (double)(4.9);
double a0_t5898 = a0_v5758;
double a0_t5899 = a0_t5897*a0_t5898;
double a0_t5900 = a0_t5896-a0_t5899;
double a0_t5901 = a0_v5746;
double a0_t5902 = (double)(1.0);
double a0_t5903 = (double)(0.58);
double a0_t5904 = a0_v5702;
double a0_t5905 = a0_t5903*a0_t5904;
double a0_t5906 = a0_t5902+a0_t5905;
double a0_t5907 = a0_t5901*a0_t5906;
double a0_t5908 = a0_t5900+a0_t5907;
double a0_v5909 = a0_t5908;
double a0_t5910 = (double)(1.0);
double a0_t5911 = a0_v5758;
double a0_t5912 = (double)(2.8);
double a0_t5913 = (double)(0.86);
double a0_t5914 = a0_v5702;
double a0_t5915 = a0_t5913*a0_t5914;
double a0_t5916 = a0_t5912+a0_t5915;
double a0_t5917 = a0_t5911*a0_t5916;
double a0_t5918 = a0_t5910+a0_t5917;
double a0_t5919 = a0_v5746;
double a0_t5920 = a0_v5746;
double a0_t5921 = a0_t5919*a0_t5920;
double a0_t5922 = (double)(9.3);
double a0_t5923 = (double)(2.0);
double a0_t5924 = a0_v5702;
double a0_t5925 = a0_t5923*a0_t5924;
double a0_t5926 = a0_t5922+a0_t5925;
double a0_t5927 = a0_t5921*a0_t5926;
double a0_t5928 = a0_t5918+a0_t5927;
double a0_v5929 = a0_t5928;
uint32_t a0_t5930 = (uint32_t)(64ULL);
uint32_t a0_t5931 = (uint32_t)(3ULL);
uint32_t a0_t5932 = a0_v5681;
uint32_t a0_t5933 = a0_v5666;
uint32_t a0_t5934 = (uint32_t)(1ULL);
uint32_t a0_t5935 = (uint32_t)((uint64_t)a0_t5933+(uint64_t)a0_t5934);
uint32_t a0_t5936 = (uint32_t)((uint64_t)a0_t5932*(uint64_t)a0_t5935);
uint32_t a0_t5937 = a0_v5704;
uint32_t a0_t5938 = (uint32_t)((uint64_t)a0_t5936+(uint64_t)a0_t5937);
uint32_t a0_t5939 = (uint32_t)((uint64_t)a0_t5931*(uint64_t)a0_t5938);
uint32_t a0_t5940 = (uint32_t)((uint64_t)a0_t5930+(uint64_t)a0_t5939);
uint32_t a0_v5941 = a0_t5940;
float* a0_t5942 = a0_v5663;
uint32_t a0_t5943 = a0_v5941;
void *a0_p5944 = (uint8_t*)a0_t5942 + (intptr_t)a0_t5943 * (intptr_t)sizeof(float);
double a0_t5945 = a0_v5929;
double a0_t5946 = a0_v5778;
double a0_t5949 = a0_v5909;
double a0_t5948 = cos(a0_t5949);
double a0_t5950 = a0_t5946*a0_t5948;
double a0_t5951 = a0_v5780;
double a0_t5954 = a0_v5909;
double a0_t5953 = sin(a0_t5954);
double a0_t5955 = a0_t5951*a0_t5953;
double a0_t5956 = a0_t5950-a0_t5955;
double a0_t5957 = a0_t5945*a0_t5956;
float a0_t5958 = (float)a0_t5957;
__builtin_memcpy(a0_p5944,&a0_t5958,sizeof(a0_t5958));
float* a0_t5960 = a0_v5663;
uint32_t a0_t5961 = a0_v5941;
uint32_t a0_t5962 = (uint32_t)(1ULL);
uint32_t a0_t5963 = (uint32_t)((uint64_t)a0_t5961+(uint64_t)a0_t5962);
void *a0_p5964 = (uint8_t*)a0_t5960 + (intptr_t)a0_t5963 * (intptr_t)sizeof(float);
double a0_t5965 = a0_v5929;
double a0_t5966 = a0_v5778;
double a0_t5969 = a0_v5909;
double a0_t5968 = sin(a0_t5969);
double a0_t5970 = a0_t5966*a0_t5968;
double a0_t5971 = a0_v5780;
double a0_t5974 = a0_v5909;
double a0_t5973 = cos(a0_t5974);
double a0_t5975 = a0_t5971*a0_t5973;
double a0_t5976 = a0_t5970+a0_t5975;
double a0_t5977 = a0_t5965*a0_t5976;
float a0_t5978 = (float)a0_t5977;
__builtin_memcpy(a0_p5964,&a0_t5978,sizeof(a0_t5978));
float* a0_t5980 = a0_v5663;
uint32_t a0_t5981 = a0_v5941;
uint32_t a0_t5982 = (uint32_t)(2ULL);
uint32_t a0_t5983 = (uint32_t)((uint64_t)a0_t5981+(uint64_t)a0_t5982);
void *a0_p5984 = (uint8_t*)a0_t5980 + (intptr_t)a0_t5983 * (intptr_t)sizeof(float);
double a0_t5985 = (double)(1.0);
double a0_t5986 = a0_v5746;
double a0_t5987 = a0_t5985-a0_t5986;
double a0_t5988 = (double)(0.53);
double a0_t5989 = (double)(0.47);
double a0_t5990 = a0_v5730;
double a0_t5991 = a0_t5989*a0_t5990;
double a0_t5992 = a0_t5988+a0_t5991;
double a0_t5993 = a0_t5987*a0_t5992;
double a0_t5994 = (double)(0.74);
double a0_t5995 = (double)(0.26);
double a0_t5998 = a0_v5695;
double a0_t5999 = (double)(2.0);
double a0_t6000 = a0_v5776;
double a0_t6001 = a0_t5999*a0_t6000;
double a0_t6002 = a0_t5998+a0_t6001;
double a0_t6003 = a0_v5675;
double a0_t6004 = a0_t6002+a0_t6003;
double a0_t5997 = sin(a0_t6004);
double a0_t6005 = a0_t5995*a0_t5997;
double a0_t6006 = a0_t5994+a0_t6005;
double a0_t6007 = a0_t5993*a0_t6006;
float a0_t6008 = (float)a0_t6007;
__builtin_memcpy(a0_p5984,&a0_t6008,sizeof(a0_t6008));
void *a0_p6010 = (void*)&a0_v5704;
uint32_t a0_t6010;
__builtin_memcpy(&a0_t6010,a0_p6010,sizeof(a0_t6010));
uint32_t a0_t6011 = (uint32_t)(1ULL);
uint32_t a0_t6012 = (uint32_t)((uint64_t)a0_t6010+(uint64_t)a0_t6011);
__builtin_memcpy(a0_p6010,&a0_t6012,sizeof(a0_t6012));
}
}
void *a0_p6014 = (void*)&a0_v5681;
uint32_t a0_t6014;
__builtin_memcpy(&a0_t6014,a0_p6014,sizeof(a0_t6014));
uint32_t a0_t6015 = (uint32_t)(1ULL);
uint32_t a0_t6016 = (uint32_t)((uint64_t)a0_t6014+(uint64_t)a0_t6015);
__builtin_memcpy(a0_p6014,&a0_t6016,sizeof(a0_t6016));
}
}
}
static a0_s2149 a0_f7724(void) {
uint64_t a0_t7730 = (uint64_t)(0ULL);
a0_s2140* a0_t7729 = (a0_s2140*)(uintptr_t)a0_t7730;
uint64_t a0_t7732 = (uint64_t)(0ULL);
uint64_t a0_t7734 = (uint64_t)(0ULL);
a0_s2149 a0_t7727;
a0_t7727.a0_m7319 = a0_t7729;
a0_t7727.a0_m7320 = a0_t7732;
a0_t7727.a0_m7321 = a0_t7734;
return a0_t7727;
}
static void a0_f7736(a0_s2149* a0_v7756) {
a0_s2149* a0_t7742 = a0_v7756;
void *a0_p7741 = (uint8_t*)a0_t7742 + 0ULL;
a0_s2140* a0_t7741;
__builtin_memcpy(&a0_t7741,a0_p7741,sizeof(a0_t7741));
a0_f8238(a0_t7741);
a0_unit a0_t7739 = {};
a0_s2149* a0_t7745 = a0_v7756;
void *a0_p7744 = (uint8_t*)a0_t7745 + 0ULL;
uint64_t a0_t7747 = (uint64_t)(0ULL);
a0_s2140* a0_t7746 = (a0_s2140*)(uintptr_t)a0_t7747;
__builtin_memcpy(a0_p7744,&a0_t7746,sizeof(a0_t7746));
a0_s2149* a0_t7750 = a0_v7756;
void *a0_p7749 = (uint8_t*)a0_t7750 + 8ULL;
uint64_t a0_t7751 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p7749,&a0_t7751,sizeof(a0_t7751));
a0_s2149* a0_t7754 = a0_v7756;
void *a0_p7753 = (uint8_t*)a0_t7754 + 16ULL;
uint64_t a0_t7755 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p7753,&a0_t7755,sizeof(a0_t7755));
}
static bool a0_f7757(a0_s2149* a0_v7843,a0_s2140 a0_v7844) {
uint64_t a0_t7763 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t7762 = (uint64_t)a0_t7763;
uint64_t a0_t7765 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t7764 = (uint64_t)a0_t7765;
uint64_t a0_t7760 = a0_f147(a0_t7762,a0_t7764);
uint64_t a0_v7759 = a0_t7760;
a0_s2149* a0_t7769 = a0_v7843;
void *a0_p7768 = (uint8_t*)a0_t7769 + 8ULL;
uint64_t a0_t7768;
__builtin_memcpy(&a0_t7768,a0_p7768,sizeof(a0_t7768));
uint64_t a0_t7770 = a0_v7759;
bool a0_t7767 = a0_t7768>=a0_t7770;
if (a0_t7767) {
bool a0_t7773 = false;
return a0_t7773;
}
a0_s2149* a0_t7777 = a0_v7843;
void *a0_p7776 = (uint8_t*)a0_t7777 + 8ULL;
uint64_t a0_t7776;
__builtin_memcpy(&a0_t7776,a0_p7776,sizeof(a0_t7776));
uint64_t a0_t7778 = (uint64_t)(1ULL);
uint64_t a0_t7775 = (uint64_t)((uint64_t)a0_t7776+(uint64_t)a0_t7778);
uint64_t a0_v7774 = a0_t7775;
uint64_t a0_t7781 = a0_v7774;
a0_s2149* a0_t7783 = a0_v7843;
void *a0_p7782 = (uint8_t*)a0_t7783 + 16ULL;
uint64_t a0_t7782;
__builtin_memcpy(&a0_t7782,a0_p7782,sizeof(a0_t7782));
bool a0_t7780 = a0_t7781>a0_t7782;
if (a0_t7780) {
uint64_t a0_t7786;
uint64_t a0_t7789 = a0_v7759;
uint64_t a0_t7790 = (uint64_t)(4ULL);
bool a0_t7788 = a0_t7789<a0_t7790;
if (a0_t7788) {
uint64_t a0_t7796 = a0_v7774;
a0_t7786 = a0_t7796;goto a0_yield7786;
}
else {
{
uint64_t a0_t7793 = (uint64_t)(4ULL);
a0_t7786 = a0_t7793;goto a0_yield7786;
}
}
a0_yield7786:;
uint64_t a0_v7785 = a0_t7786;
a0_s2149* a0_t7800 = a0_v7843;
void *a0_p7799 = (uint8_t*)a0_t7800 + 16ULL;
uint64_t a0_t7799;
__builtin_memcpy(&a0_t7799,a0_p7799,sizeof(a0_t7799));
uint64_t a0_t7801 = (uint64_t)(0ULL);
bool a0_t7798 = a0_t7799>a0_t7801;
if (a0_t7798) {
a0_s2149* a0_t7806 = a0_v7843;
void *a0_p7805 = (uint8_t*)a0_t7806 + 16ULL;
uint64_t a0_t7805;
__builtin_memcpy(&a0_t7805,a0_p7805,sizeof(a0_t7805));
uint64_t a0_t7808 = a0_v7759;
uint64_t a0_t7809 = (uint64_t)(2ULL);
uint64_t a0_t7807 = (uint64_t)a0_udiv(a0_t7808,a0_t7809,64,0);
bool a0_t7804 = a0_t7805>a0_t7807;
if (a0_t7804) {
void *a0_p7819 = (void*)&a0_v7785;
uint64_t a0_t7820 = a0_v7774;
__builtin_memcpy(a0_p7819,&a0_t7820,sizeof(a0_t7820));
}
else {
{
void *a0_p7812 = (void*)&a0_v7785;
a0_s2149* a0_t7815 = a0_v7843;
void *a0_p7814 = (uint8_t*)a0_t7815 + 16ULL;
uint64_t a0_t7814;
__builtin_memcpy(&a0_t7814,a0_p7814,sizeof(a0_t7814));
uint64_t a0_t7816 = (uint64_t)(2ULL);
uint64_t a0_t7813 = (uint64_t)((uint64_t)a0_t7814*(uint64_t)a0_t7816);
__builtin_memcpy(a0_p7812,&a0_t7813,sizeof(a0_t7813));
}
}
}
a0_s2149* a0_t7825 = a0_v7843;
uint64_t a0_t7826 = a0_v7785;
bool a0_t7823 = a0_f8275(a0_t7825,a0_t7826);
bool a0_t7822 = !a0_t7823;
if (a0_t7822) {
bool a0_t7829 = false;
return a0_t7829;
}
}
a0_s2149* a0_t7833 = a0_v7843;
void *a0_p7832 = (uint8_t*)a0_t7833 + 0ULL;
a0_s2140* a0_t7832;
__builtin_memcpy(&a0_t7832,a0_p7832,sizeof(a0_t7832));
a0_s2149* a0_t7835 = a0_v7843;
void *a0_p7834 = (uint8_t*)a0_t7835 + 8ULL;
uint64_t a0_t7834;
__builtin_memcpy(&a0_t7834,a0_p7834,sizeof(a0_t7834));
void *a0_p7831 = (uint8_t*)a0_t7832 + (intptr_t)a0_t7834 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t7836 = a0_v7844;
__builtin_memcpy(a0_p7831,&a0_t7836,sizeof(a0_t7836));
a0_s2149* a0_t7839 = a0_v7843;
void *a0_p7838 = (uint8_t*)a0_t7839 + 8ULL;
uint64_t a0_t7840 = a0_v7774;
__builtin_memcpy(a0_p7838,&a0_t7840,sizeof(a0_t7840));
bool a0_t7842 = true;
return a0_t7842;
}
static a0_s1797 a0_f8022(void) {
uint64_t a0_t8028 = (uint64_t)(0ULL);
a0_s1788* a0_t8027 = (a0_s1788*)(uintptr_t)a0_t8028;
uint64_t a0_t8030 = (uint64_t)(0ULL);
uint64_t a0_t8032 = (uint64_t)(0ULL);
a0_s1797 a0_t8025;
a0_t8025.a0_m7322 = a0_t8027;
a0_t8025.a0_m7324 = a0_t8030;
a0_t8025.a0_m7325 = a0_t8032;
return a0_t8025;
}
static void a0_f8050(a0_s1797* a0_v8070) {
a0_s1797* a0_t8056 = a0_v8070;
void *a0_p8055 = (uint8_t*)a0_t8056 + 0ULL;
a0_s1788* a0_t8055;
__builtin_memcpy(&a0_t8055,a0_p8055,sizeof(a0_t8055));
a0_f8444(a0_t8055);
a0_unit a0_t8053 = {};
a0_s1797* a0_t8059 = a0_v8070;
void *a0_p8058 = (uint8_t*)a0_t8059 + 0ULL;
uint64_t a0_t8061 = (uint64_t)(0ULL);
a0_s1788* a0_t8060 = (a0_s1788*)(uintptr_t)a0_t8061;
__builtin_memcpy(a0_p8058,&a0_t8060,sizeof(a0_t8060));
a0_s1797* a0_t8064 = a0_v8070;
void *a0_p8063 = (uint8_t*)a0_t8064 + 8ULL;
uint64_t a0_t8065 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p8063,&a0_t8065,sizeof(a0_t8065));
a0_s1797* a0_t8068 = a0_v8070;
void *a0_p8067 = (uint8_t*)a0_t8068 + 16ULL;
uint64_t a0_t8069 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p8067,&a0_t8069,sizeof(a0_t8069));
}
static bool a0_f8086(a0_s1797* a0_v8172,a0_s1788 a0_v8173) {
uint64_t a0_t8092 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8091 = (uint64_t)a0_t8092;
uint64_t a0_t8094 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8093 = (uint64_t)a0_t8094;
uint64_t a0_t8089 = a0_f147(a0_t8091,a0_t8093);
uint64_t a0_v8088 = a0_t8089;
a0_s1797* a0_t8098 = a0_v8172;
void *a0_p8097 = (uint8_t*)a0_t8098 + 8ULL;
uint64_t a0_t8097;
__builtin_memcpy(&a0_t8097,a0_p8097,sizeof(a0_t8097));
uint64_t a0_t8099 = a0_v8088;
bool a0_t8096 = a0_t8097>=a0_t8099;
if (a0_t8096) {
bool a0_t8102 = false;
return a0_t8102;
}
a0_s1797* a0_t8106 = a0_v8172;
void *a0_p8105 = (uint8_t*)a0_t8106 + 8ULL;
uint64_t a0_t8105;
__builtin_memcpy(&a0_t8105,a0_p8105,sizeof(a0_t8105));
uint64_t a0_t8107 = (uint64_t)(1ULL);
uint64_t a0_t8104 = (uint64_t)((uint64_t)a0_t8105+(uint64_t)a0_t8107);
uint64_t a0_v8103 = a0_t8104;
uint64_t a0_t8110 = a0_v8103;
a0_s1797* a0_t8112 = a0_v8172;
void *a0_p8111 = (uint8_t*)a0_t8112 + 16ULL;
uint64_t a0_t8111;
__builtin_memcpy(&a0_t8111,a0_p8111,sizeof(a0_t8111));
bool a0_t8109 = a0_t8110>a0_t8111;
if (a0_t8109) {
uint64_t a0_t8115;
uint64_t a0_t8118 = a0_v8088;
uint64_t a0_t8119 = (uint64_t)(4ULL);
bool a0_t8117 = a0_t8118<a0_t8119;
if (a0_t8117) {
uint64_t a0_t8125 = a0_v8103;
a0_t8115 = a0_t8125;goto a0_yield8115;
}
else {
{
uint64_t a0_t8122 = (uint64_t)(4ULL);
a0_t8115 = a0_t8122;goto a0_yield8115;
}
}
a0_yield8115:;
uint64_t a0_v8114 = a0_t8115;
a0_s1797* a0_t8129 = a0_v8172;
void *a0_p8128 = (uint8_t*)a0_t8129 + 16ULL;
uint64_t a0_t8128;
__builtin_memcpy(&a0_t8128,a0_p8128,sizeof(a0_t8128));
uint64_t a0_t8130 = (uint64_t)(0ULL);
bool a0_t8127 = a0_t8128>a0_t8130;
if (a0_t8127) {
a0_s1797* a0_t8135 = a0_v8172;
void *a0_p8134 = (uint8_t*)a0_t8135 + 16ULL;
uint64_t a0_t8134;
__builtin_memcpy(&a0_t8134,a0_p8134,sizeof(a0_t8134));
uint64_t a0_t8137 = a0_v8088;
uint64_t a0_t8138 = (uint64_t)(2ULL);
uint64_t a0_t8136 = (uint64_t)a0_udiv(a0_t8137,a0_t8138,64,0);
bool a0_t8133 = a0_t8134>a0_t8136;
if (a0_t8133) {
void *a0_p8148 = (void*)&a0_v8114;
uint64_t a0_t8149 = a0_v8103;
__builtin_memcpy(a0_p8148,&a0_t8149,sizeof(a0_t8149));
}
else {
{
void *a0_p8141 = (void*)&a0_v8114;
a0_s1797* a0_t8144 = a0_v8172;
void *a0_p8143 = (uint8_t*)a0_t8144 + 16ULL;
uint64_t a0_t8143;
__builtin_memcpy(&a0_t8143,a0_p8143,sizeof(a0_t8143));
uint64_t a0_t8145 = (uint64_t)(2ULL);
uint64_t a0_t8142 = (uint64_t)((uint64_t)a0_t8143*(uint64_t)a0_t8145);
__builtin_memcpy(a0_p8141,&a0_t8142,sizeof(a0_t8142));
}
}
}
a0_s1797* a0_t8154 = a0_v8172;
uint64_t a0_t8155 = a0_v8114;
bool a0_t8152 = a0_f8481(a0_t8154,a0_t8155);
bool a0_t8151 = !a0_t8152;
if (a0_t8151) {
bool a0_t8158 = false;
return a0_t8158;
}
}
a0_s1797* a0_t8162 = a0_v8172;
void *a0_p8161 = (uint8_t*)a0_t8162 + 0ULL;
a0_s1788* a0_t8161;
__builtin_memcpy(&a0_t8161,a0_p8161,sizeof(a0_t8161));
a0_s1797* a0_t8164 = a0_v8172;
void *a0_p8163 = (uint8_t*)a0_t8164 + 8ULL;
uint64_t a0_t8163;
__builtin_memcpy(&a0_t8163,a0_p8163,sizeof(a0_t8163));
void *a0_p8160 = (uint8_t*)a0_t8161 + (intptr_t)a0_t8163 * (intptr_t)sizeof(a0_s1788);
a0_s1788 a0_t8165 = a0_v8173;
__builtin_memcpy(a0_p8160,&a0_t8165,sizeof(a0_t8165));
a0_s1797* a0_t8168 = a0_v8172;
void *a0_p8167 = (uint8_t*)a0_t8168 + 8ULL;
uint64_t a0_t8169 = a0_v8103;
__builtin_memcpy(a0_p8167,&a0_t8169,sizeof(a0_t8169));
bool a0_t8171 = true;
return a0_t8171;
}
static void a0_f8238(a0_s2140* a0_v8274) {
uint64_t a0_t8243 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t8244 = (uint64_t)(0ULL);
bool a0_t8242 = a0_t8243==a0_t8244;
bool a0_t8241 = a0_t8242;
if (!a0_t8241) {
a0_s2140* a0_t8246 = a0_v8274;
uint64_t a0_t8248 = (uint64_t)(0ULL);
a0_s2140* a0_t8247 = (a0_s2140*)(uintptr_t)a0_t8248;
bool a0_t8245 = a0_t8246==a0_t8247;
a0_t8241 = a0_t8245;
}
if (a0_t8241) {
return;
}
uint64_t a0_t8253 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t8254 = (uint64_t)_Alignof(uint64_t);
bool a0_t8252 = a0_t8253>a0_t8254;
if (a0_t8252) {
a0_s2140* a0_t8266 = a0_v8274;
uint64_t a0_t8265 = (uint64_t)(uintptr_t)a0_t8266;
uint64_t a0_t8268 = (uint64_t)sizeof(void*);
uint64_t a0_t8267 = (uint64_t)a0_t8268;
uint64_t a0_t8264 = (uint64_t)((uint64_t)a0_t8265-(uint64_t)a0_t8267);
void** a0_t8263 = (void**)(uintptr_t)a0_t8264;
void** a0_v8262 = a0_t8263;
void** a0_t8273 = a0_v8262;
void *a0_p8272 = a0_t8273;
void* a0_t8272;
__builtin_memcpy(&a0_t8272,a0_p8272,sizeof(a0_t8272));
free(a0_t8272);
a0_unit a0_t8270 = {};
}
else {
{
a0_s2140* a0_t8260 = a0_v8274;
void* a0_t8259 = (void*)a0_t8260;
free(a0_t8259);
a0_unit a0_t8257 = {};
}
}
}
static bool a0_f8275(a0_s2149* a0_v8442,uint64_t a0_v8443) {
uint64_t a0_t8279 = a0_v8443;
a0_s2149* a0_t8281 = a0_v8442;
void *a0_p8280 = (uint8_t*)a0_t8281 + 16ULL;
uint64_t a0_t8280;
__builtin_memcpy(&a0_t8280,a0_p8280,sizeof(a0_t8280));
bool a0_t8278 = a0_t8279<=a0_t8280;
if (a0_t8278) {
bool a0_t8284 = true;
return a0_t8284;
}
uint64_t a0_t8287 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t8286 = (uint64_t)a0_t8287;
uint64_t a0_v8285 = a0_t8286;
uint64_t a0_t8290 = a0_v8285;
uint64_t a0_t8291 = (uint64_t)(0ULL);
bool a0_t8289 = a0_t8290==a0_t8291;
if (a0_t8289) {
a0_s2149* a0_t8295 = a0_v8442;
void *a0_p8294 = (uint8_t*)a0_t8295 + 0ULL;
uint64_t a0_t8297 = (uint64_t)_Alignof(a0_s2140);
a0_s2140* a0_t8296 = (a0_s2140*)(uintptr_t)a0_t8297;
__builtin_memcpy(a0_p8294,&a0_t8296,sizeof(a0_t8296));
a0_s2149* a0_t8300 = a0_v8442;
void *a0_p8299 = (uint8_t*)a0_t8300 + 16ULL;
uint64_t a0_t8301 = a0_v8443;
__builtin_memcpy(a0_p8299,&a0_t8301,sizeof(a0_t8301));
bool a0_t8303 = true;
return a0_t8303;
}
uint64_t a0_t8306 = a0_v8443;
uint64_t a0_t8310 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t8309 = (uint64_t)a0_t8310;
uint64_t a0_t8312 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t8311 = (uint64_t)a0_t8312;
uint64_t a0_t8307 = a0_f147(a0_t8309,a0_t8311);
bool a0_t8305 = a0_t8306>a0_t8307;
if (a0_t8305) {
bool a0_t8315 = false;
return a0_t8315;
}
uint64_t a0_t8318 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t8317 = (uint64_t)a0_t8318;
uint64_t a0_v8316 = a0_t8317;
uint64_t a0_t8321 = a0_v8316;
uint64_t a0_t8323 = (uint64_t)_Alignof(uint64_t);
uint64_t a0_t8322 = (uint64_t)a0_t8323;
bool a0_t8320 = a0_t8321>a0_t8322;
if (a0_t8320) {
uint64_t a0_t8327 = (uint64_t)sizeof(void*);
uint64_t a0_t8326 = (uint64_t)a0_t8327;
uint64_t a0_v8325 = a0_t8326;
uint64_t a0_t8331 = a0_v8325;
uint64_t a0_t8332 = a0_v8316;
uint64_t a0_t8330 = (uint64_t)((uint64_t)a0_t8331+(uint64_t)a0_t8332);
uint64_t a0_t8333 = (uint64_t)(1ULL);
uint64_t a0_t8329 = (uint64_t)((uint64_t)a0_t8330-(uint64_t)a0_t8333);
uint64_t a0_v8328 = a0_t8329;
uint64_t a0_t8340 = a0_v8443;
uint64_t a0_t8341 = a0_v8285;
uint64_t a0_t8339 = (uint64_t)((uint64_t)a0_t8340*(uint64_t)a0_t8341);
uint64_t a0_t8342 = a0_v8328;
uint64_t a0_t8338 = (uint64_t)((uint64_t)a0_t8339+(uint64_t)a0_t8342);
uint64_t a0_t8337 = (uint64_t)a0_t8338;
void* a0_t8335 = malloc(a0_t8337);
void* a0_v8334 = a0_t8335;
void* a0_t8345 = a0_v8334;
uint64_t a0_t8347 = (uint64_t)(0ULL);
void* a0_t8346 = (void*)(uintptr_t)a0_t8347;
bool a0_t8344 = a0_t8345==a0_t8346;
if (a0_t8344) {
bool a0_t8350 = false;
return a0_t8350;
}
void* a0_t8354 = a0_v8334;
uint64_t a0_t8353 = (uint64_t)(uintptr_t)a0_t8354;
uint64_t a0_t8355 = a0_v8325;
uint64_t a0_t8352 = (uint64_t)((uint64_t)a0_t8353+(uint64_t)a0_t8355);
uint64_t a0_v8351 = a0_t8352;
uint64_t a0_t8359 = a0_v8316;
uint64_t a0_t8361 = a0_v8351;
uint64_t a0_t8362 = a0_v8316;
uint64_t a0_t8360 = (uint64_t)a0_udiv(a0_t8361,a0_t8362,64,1);
uint64_t a0_t8358 = (uint64_t)((uint64_t)a0_t8359-(uint64_t)a0_t8360);
uint64_t a0_t8363 = a0_v8316;
uint64_t a0_t8357 = (uint64_t)a0_udiv(a0_t8358,a0_t8363,64,1);
uint64_t a0_v8356 = a0_t8357;
uint64_t a0_t8367 = a0_v8351;
uint64_t a0_t8368 = a0_v8356;
uint64_t a0_t8366 = (uint64_t)((uint64_t)a0_t8367+(uint64_t)a0_t8368);
a0_s2140* a0_t8365 = (a0_s2140*)(uintptr_t)a0_t8366;
a0_s2140* a0_v8364 = a0_t8365;
a0_s2140* a0_t8373 = a0_v8364;
uint64_t a0_t8372 = (uint64_t)(uintptr_t)a0_t8373;
uint64_t a0_t8374 = a0_v8325;
uint64_t a0_t8371 = (uint64_t)((uint64_t)a0_t8372-(uint64_t)a0_t8374);
void** a0_t8370 = (void**)(uintptr_t)a0_t8371;
void** a0_v8369 = a0_t8370;
void** a0_t8377 = a0_v8369;
void *a0_p8376 = a0_t8377;
void* a0_t8378 = a0_v8334;
__builtin_memcpy(a0_p8376,&a0_t8378,sizeof(a0_t8378));
a0_s2149* a0_t8382 = a0_v8442;
void *a0_p8381 = (uint8_t*)a0_t8382 + 8ULL;
uint64_t a0_t8381;
__builtin_memcpy(&a0_t8381,a0_p8381,sizeof(a0_t8381));
uint64_t a0_t8383 = (uint64_t)(0ULL);
bool a0_t8380 = a0_t8381!=a0_t8383;
if (a0_t8380) {
a0_s2140* a0_t8389 = a0_v8364;
void* a0_t8388 = (void*)a0_t8389;
a0_s2149* a0_t8392 = a0_v8442;
void *a0_p8391 = (uint8_t*)a0_t8392 + 0ULL;
a0_s2140* a0_t8391;
__builtin_memcpy(&a0_t8391,a0_p8391,sizeof(a0_t8391));
void* a0_t8390 = (void*)a0_t8391;
a0_s2149* a0_t8396 = a0_v8442;
void *a0_p8395 = (uint8_t*)a0_t8396 + 8ULL;
uint64_t a0_t8395;
__builtin_memcpy(&a0_t8395,a0_p8395,sizeof(a0_t8395));
uint64_t a0_t8397 = a0_v8285;
uint64_t a0_t8394 = (uint64_t)((uint64_t)a0_t8395*(uint64_t)a0_t8397);
uint64_t a0_t8393 = (uint64_t)a0_t8394;
void* a0_t8386 = memcpy(a0_t8388,a0_t8390,a0_t8393);
}
a0_s2149* a0_t8402 = a0_v8442;
void *a0_p8401 = (uint8_t*)a0_t8402 + 0ULL;
a0_s2140* a0_t8401;
__builtin_memcpy(&a0_t8401,a0_p8401,sizeof(a0_t8401));
a0_f8238(a0_t8401);
a0_unit a0_t8399 = {};
a0_s2149* a0_t8405 = a0_v8442;
void *a0_p8404 = (uint8_t*)a0_t8405 + 0ULL;
a0_s2140* a0_t8406 = a0_v8364;
__builtin_memcpy(a0_p8404,&a0_t8406,sizeof(a0_t8406));
a0_s2149* a0_t8409 = a0_v8442;
void *a0_p8408 = (uint8_t*)a0_t8409 + 16ULL;
uint64_t a0_t8410 = a0_v8443;
__builtin_memcpy(a0_p8408,&a0_t8410,sizeof(a0_t8410));
bool a0_t8412 = true;
return a0_t8412;
}
a0_s2149* a0_t8419 = a0_v8442;
void *a0_p8418 = (uint8_t*)a0_t8419 + 0ULL;
a0_s2140* a0_t8418;
__builtin_memcpy(&a0_t8418,a0_p8418,sizeof(a0_t8418));
void* a0_t8417 = (void*)a0_t8418;
uint64_t a0_t8422 = a0_v8443;
uint64_t a0_t8423 = a0_v8285;
uint64_t a0_t8421 = (uint64_t)((uint64_t)a0_t8422*(uint64_t)a0_t8423);
uint64_t a0_t8420 = (uint64_t)a0_t8421;
void* a0_t8415 = realloc(a0_t8417,a0_t8420);
a0_s2140* a0_t8414 = (a0_s2140*)a0_t8415;
a0_s2140* a0_v8413 = a0_t8414;
a0_s2140* a0_t8426 = a0_v8413;
uint64_t a0_t8428 = (uint64_t)(0ULL);
a0_s2140* a0_t8427 = (a0_s2140*)(uintptr_t)a0_t8428;
bool a0_t8425 = a0_t8426==a0_t8427;
if (a0_t8425) {
bool a0_t8431 = false;
return a0_t8431;
}
a0_s2149* a0_t8434 = a0_v8442;
void *a0_p8433 = (uint8_t*)a0_t8434 + 0ULL;
a0_s2140* a0_t8435 = a0_v8413;
__builtin_memcpy(a0_p8433,&a0_t8435,sizeof(a0_t8435));
a0_s2149* a0_t8438 = a0_v8442;
void *a0_p8437 = (uint8_t*)a0_t8438 + 16ULL;
uint64_t a0_t8439 = a0_v8443;
__builtin_memcpy(a0_p8437,&a0_t8439,sizeof(a0_t8439));
bool a0_t8441 = true;
return a0_t8441;
}
static void a0_f8444(a0_s1788* a0_v8480) {
uint64_t a0_t8449 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8450 = (uint64_t)(0ULL);
bool a0_t8448 = a0_t8449==a0_t8450;
bool a0_t8447 = a0_t8448;
if (!a0_t8447) {
a0_s1788* a0_t8452 = a0_v8480;
uint64_t a0_t8454 = (uint64_t)(0ULL);
a0_s1788* a0_t8453 = (a0_s1788*)(uintptr_t)a0_t8454;
bool a0_t8451 = a0_t8452==a0_t8453;
a0_t8447 = a0_t8451;
}
if (a0_t8447) {
return;
}
uint64_t a0_t8459 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8460 = (uint64_t)_Alignof(uint64_t);
bool a0_t8458 = a0_t8459>a0_t8460;
if (a0_t8458) {
a0_s1788* a0_t8472 = a0_v8480;
uint64_t a0_t8471 = (uint64_t)(uintptr_t)a0_t8472;
uint64_t a0_t8474 = (uint64_t)sizeof(void*);
uint64_t a0_t8473 = (uint64_t)a0_t8474;
uint64_t a0_t8470 = (uint64_t)((uint64_t)a0_t8471-(uint64_t)a0_t8473);
void** a0_t8469 = (void**)(uintptr_t)a0_t8470;
void** a0_v8468 = a0_t8469;
void** a0_t8479 = a0_v8468;
void *a0_p8478 = a0_t8479;
void* a0_t8478;
__builtin_memcpy(&a0_t8478,a0_p8478,sizeof(a0_t8478));
free(a0_t8478);
a0_unit a0_t8476 = {};
}
else {
{
a0_s1788* a0_t8466 = a0_v8480;
void* a0_t8465 = (void*)a0_t8466;
free(a0_t8465);
a0_unit a0_t8463 = {};
}
}
}
static bool a0_f8481(a0_s1797* a0_v8648,uint64_t a0_v8649) {
uint64_t a0_t8485 = a0_v8649;
a0_s1797* a0_t8487 = a0_v8648;
void *a0_p8486 = (uint8_t*)a0_t8487 + 16ULL;
uint64_t a0_t8486;
__builtin_memcpy(&a0_t8486,a0_p8486,sizeof(a0_t8486));
bool a0_t8484 = a0_t8485<=a0_t8486;
if (a0_t8484) {
bool a0_t8490 = true;
return a0_t8490;
}
uint64_t a0_t8493 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8492 = (uint64_t)a0_t8493;
uint64_t a0_v8491 = a0_t8492;
uint64_t a0_t8496 = a0_v8491;
uint64_t a0_t8497 = (uint64_t)(0ULL);
bool a0_t8495 = a0_t8496==a0_t8497;
if (a0_t8495) {
a0_s1797* a0_t8501 = a0_v8648;
void *a0_p8500 = (uint8_t*)a0_t8501 + 0ULL;
uint64_t a0_t8503 = (uint64_t)_Alignof(a0_s1788);
a0_s1788* a0_t8502 = (a0_s1788*)(uintptr_t)a0_t8503;
__builtin_memcpy(a0_p8500,&a0_t8502,sizeof(a0_t8502));
a0_s1797* a0_t8506 = a0_v8648;
void *a0_p8505 = (uint8_t*)a0_t8506 + 16ULL;
uint64_t a0_t8507 = a0_v8649;
__builtin_memcpy(a0_p8505,&a0_t8507,sizeof(a0_t8507));
bool a0_t8509 = true;
return a0_t8509;
}
uint64_t a0_t8512 = a0_v8649;
uint64_t a0_t8516 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8515 = (uint64_t)a0_t8516;
uint64_t a0_t8518 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8517 = (uint64_t)a0_t8518;
uint64_t a0_t8513 = a0_f147(a0_t8515,a0_t8517);
bool a0_t8511 = a0_t8512>a0_t8513;
if (a0_t8511) {
bool a0_t8521 = false;
return a0_t8521;
}
uint64_t a0_t8524 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8523 = (uint64_t)a0_t8524;
uint64_t a0_v8522 = a0_t8523;
uint64_t a0_t8527 = a0_v8522;
uint64_t a0_t8529 = (uint64_t)_Alignof(uint64_t);
uint64_t a0_t8528 = (uint64_t)a0_t8529;
bool a0_t8526 = a0_t8527>a0_t8528;
if (a0_t8526) {
uint64_t a0_t8533 = (uint64_t)sizeof(void*);
uint64_t a0_t8532 = (uint64_t)a0_t8533;
uint64_t a0_v8531 = a0_t8532;
uint64_t a0_t8537 = a0_v8531;
uint64_t a0_t8538 = a0_v8522;
uint64_t a0_t8536 = (uint64_t)((uint64_t)a0_t8537+(uint64_t)a0_t8538);
uint64_t a0_t8539 = (uint64_t)(1ULL);
uint64_t a0_t8535 = (uint64_t)((uint64_t)a0_t8536-(uint64_t)a0_t8539);
uint64_t a0_v8534 = a0_t8535;
uint64_t a0_t8546 = a0_v8649;
uint64_t a0_t8547 = a0_v8491;
uint64_t a0_t8545 = (uint64_t)((uint64_t)a0_t8546*(uint64_t)a0_t8547);
uint64_t a0_t8548 = a0_v8534;
uint64_t a0_t8544 = (uint64_t)((uint64_t)a0_t8545+(uint64_t)a0_t8548);
uint64_t a0_t8543 = (uint64_t)a0_t8544;
void* a0_t8541 = malloc(a0_t8543);
void* a0_v8540 = a0_t8541;
void* a0_t8551 = a0_v8540;
uint64_t a0_t8553 = (uint64_t)(0ULL);
void* a0_t8552 = (void*)(uintptr_t)a0_t8553;
bool a0_t8550 = a0_t8551==a0_t8552;
if (a0_t8550) {
bool a0_t8556 = false;
return a0_t8556;
}
void* a0_t8560 = a0_v8540;
uint64_t a0_t8559 = (uint64_t)(uintptr_t)a0_t8560;
uint64_t a0_t8561 = a0_v8531;
uint64_t a0_t8558 = (uint64_t)((uint64_t)a0_t8559+(uint64_t)a0_t8561);
uint64_t a0_v8557 = a0_t8558;
uint64_t a0_t8565 = a0_v8522;
uint64_t a0_t8567 = a0_v8557;
uint64_t a0_t8568 = a0_v8522;
uint64_t a0_t8566 = (uint64_t)a0_udiv(a0_t8567,a0_t8568,64,1);
uint64_t a0_t8564 = (uint64_t)((uint64_t)a0_t8565-(uint64_t)a0_t8566);
uint64_t a0_t8569 = a0_v8522;
uint64_t a0_t8563 = (uint64_t)a0_udiv(a0_t8564,a0_t8569,64,1);
uint64_t a0_v8562 = a0_t8563;
uint64_t a0_t8573 = a0_v8557;
uint64_t a0_t8574 = a0_v8562;
uint64_t a0_t8572 = (uint64_t)((uint64_t)a0_t8573+(uint64_t)a0_t8574);
a0_s1788* a0_t8571 = (a0_s1788*)(uintptr_t)a0_t8572;
a0_s1788* a0_v8570 = a0_t8571;
a0_s1788* a0_t8579 = a0_v8570;
uint64_t a0_t8578 = (uint64_t)(uintptr_t)a0_t8579;
uint64_t a0_t8580 = a0_v8531;
uint64_t a0_t8577 = (uint64_t)((uint64_t)a0_t8578-(uint64_t)a0_t8580);
void** a0_t8576 = (void**)(uintptr_t)a0_t8577;
void** a0_v8575 = a0_t8576;
void** a0_t8583 = a0_v8575;
void *a0_p8582 = a0_t8583;
void* a0_t8584 = a0_v8540;
__builtin_memcpy(a0_p8582,&a0_t8584,sizeof(a0_t8584));
a0_s1797* a0_t8588 = a0_v8648;
void *a0_p8587 = (uint8_t*)a0_t8588 + 8ULL;
uint64_t a0_t8587;
__builtin_memcpy(&a0_t8587,a0_p8587,sizeof(a0_t8587));
uint64_t a0_t8589 = (uint64_t)(0ULL);
bool a0_t8586 = a0_t8587!=a0_t8589;
if (a0_t8586) {
a0_s1788* a0_t8595 = a0_v8570;
void* a0_t8594 = (void*)a0_t8595;
a0_s1797* a0_t8598 = a0_v8648;
void *a0_p8597 = (uint8_t*)a0_t8598 + 0ULL;
a0_s1788* a0_t8597;
__builtin_memcpy(&a0_t8597,a0_p8597,sizeof(a0_t8597));
void* a0_t8596 = (void*)a0_t8597;
a0_s1797* a0_t8602 = a0_v8648;
void *a0_p8601 = (uint8_t*)a0_t8602 + 8ULL;
uint64_t a0_t8601;
__builtin_memcpy(&a0_t8601,a0_p8601,sizeof(a0_t8601));
uint64_t a0_t8603 = a0_v8491;
uint64_t a0_t8600 = (uint64_t)((uint64_t)a0_t8601*(uint64_t)a0_t8603);
uint64_t a0_t8599 = (uint64_t)a0_t8600;
void* a0_t8592 = memcpy(a0_t8594,a0_t8596,a0_t8599);
}
a0_s1797* a0_t8608 = a0_v8648;
void *a0_p8607 = (uint8_t*)a0_t8608 + 0ULL;
a0_s1788* a0_t8607;
__builtin_memcpy(&a0_t8607,a0_p8607,sizeof(a0_t8607));
a0_f8444(a0_t8607);
a0_unit a0_t8605 = {};
a0_s1797* a0_t8611 = a0_v8648;
void *a0_p8610 = (uint8_t*)a0_t8611 + 0ULL;
a0_s1788* a0_t8612 = a0_v8570;
__builtin_memcpy(a0_p8610,&a0_t8612,sizeof(a0_t8612));
a0_s1797* a0_t8615 = a0_v8648;
void *a0_p8614 = (uint8_t*)a0_t8615 + 16ULL;
uint64_t a0_t8616 = a0_v8649;
__builtin_memcpy(a0_p8614,&a0_t8616,sizeof(a0_t8616));
bool a0_t8618 = true;
return a0_t8618;
}
a0_s1797* a0_t8625 = a0_v8648;
void *a0_p8624 = (uint8_t*)a0_t8625 + 0ULL;
a0_s1788* a0_t8624;
__builtin_memcpy(&a0_t8624,a0_p8624,sizeof(a0_t8624));
void* a0_t8623 = (void*)a0_t8624;
uint64_t a0_t8628 = a0_v8649;
uint64_t a0_t8629 = a0_v8491;
uint64_t a0_t8627 = (uint64_t)((uint64_t)a0_t8628*(uint64_t)a0_t8629);
uint64_t a0_t8626 = (uint64_t)a0_t8627;
void* a0_t8621 = realloc(a0_t8623,a0_t8626);
a0_s1788* a0_t8620 = (a0_s1788*)a0_t8621;
a0_s1788* a0_v8619 = a0_t8620;
a0_s1788* a0_t8632 = a0_v8619;
uint64_t a0_t8634 = (uint64_t)(0ULL);
a0_s1788* a0_t8633 = (a0_s1788*)(uintptr_t)a0_t8634;
bool a0_t8631 = a0_t8632==a0_t8633;
if (a0_t8631) {
bool a0_t8637 = false;
return a0_t8637;
}
a0_s1797* a0_t8640 = a0_v8648;
void *a0_p8639 = (uint8_t*)a0_t8640 + 0ULL;
a0_s1788* a0_t8641 = a0_v8619;
__builtin_memcpy(a0_p8639,&a0_t8641,sizeof(a0_t8641));
a0_s1797* a0_t8644 = a0_v8648;
void *a0_p8643 = (uint8_t*)a0_t8644 + 16ULL;
uint64_t a0_t8645 = a0_v8649;
__builtin_memcpy(a0_p8643,&a0_t8645,sizeof(a0_t8645));
bool a0_t8647 = true;
return a0_t8647;
}
