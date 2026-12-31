#if defined(__linux__)
#ifndef _XOPEN_SOURCE
#define _XOPEN_SOURCE 700
#endif
#ifndef _DEFAULT_SOURCE
#define _DEFAULT_SOURCE 1
#endif
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
/* Aether Core compiler output. */
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
typedef struct {} a0_unit;
static int64_t a0_sdiv(int64_t a,int64_t b,unsigned bits,int rem){if(!b)__builtin_trap();int64_t m=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(a==m&&b==-1)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_udiv(uint64_t a,uint64_t b,unsigned bits,int rem){(void)bits;if(!b)__builtin_trap();return rem?a%b:a/b;}
static uint64_t a0_ftou(double x,unsigned bits){if(!(x>0.0))return 0;double lim=bits==64?18446744073709551616.0:(double)(UINT64_C(1)<<bits);if(x>=lim)return bits==64?UINT64_MAX:((UINT64_C(1)<<bits)-1);return (uint64_t)x;}
static int64_t a0_ftos(double x,unsigned bits){if(x!=x)return 0;double lim=bits==64?9223372036854775808.0:(double)(UINT64_C(1)<<(bits-1));int64_t min=bits==64?INT64_MIN:-(INT64_C(1)<<(bits-1));if(x<=-lim)return min;if(x>=lim)return bits==64?INT64_MAX:-min-1;return (int64_t)x;}
typedef struct a0_s7663 a0_s7663;
typedef struct a0_s7662 a0_s7662;
typedef struct a0_s7661 a0_s7661;
typedef struct a0_s7660 a0_s7660;
typedef struct a0_s7659 a0_s7659;
typedef struct a0_s7658 a0_s7658;
typedef struct a0_s7646 a0_s7646;
typedef struct a0_s7645 a0_s7645;
typedef struct a0_s7633 a0_s7633;
typedef struct a0_s7632 a0_s7632;
typedef struct a0_s7631 a0_s7631;
typedef struct a0_s7630 a0_s7630;
typedef struct a0_s7629 a0_s7629;
typedef struct a0_s7628 a0_s7628;
typedef struct a0_s7627 a0_s7627;
typedef struct a0_s7626 a0_s7626;
typedef struct a0_s7625 a0_s7625;
typedef struct a0_s7624 a0_s7624;
typedef struct a0_s7623 a0_s7623;
typedef struct a0_s7622 a0_s7622;
typedef struct a0_s7621 a0_s7621;
typedef struct a0_s7620 a0_s7620;
typedef struct a0_s7617 a0_s7617;
typedef struct a0_s7616 a0_s7616;
typedef struct a0_s7615 a0_s7615;
typedef struct a0_s7614 a0_s7614;
typedef struct a0_a7613 a0_a7613;
typedef struct a0_a7591 a0_a7591;
typedef struct a0_a7557 a0_a7557;
typedef struct a0_a7548 a0_a7548;
typedef struct a0_a7546 a0_a7546;
typedef struct a0_s6270 a0_s6270;
typedef struct a0_s6265 a0_s6265;
typedef struct a0_s6259 a0_s6259;
typedef struct a0_s5550 a0_s5550;
typedef struct a0_s4792 a0_s4792;
typedef struct a0_s4697 a0_s4697;
typedef struct a0_s4104 a0_s4104;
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
struct a0_s7663 {
int32_t a0_m7611;
};
struct a0_s1401 {
uint8_t* a0_m1403;
uint64_t a0_m1404;
uint64_t a0_m1405;
bool a0_m1406;
};
struct a0_s1797 {
a0_s1788* a0_m7552;
uint64_t a0_m7554;
uint64_t a0_m7555;
};
struct a0_s1794 {
a0_s1401 a0_m1796;
a0_s1797 a0_m1798;
};
struct a0_s7662 {
a0_s1794 a0_m7609;
};
struct a0_s7661 {
int32_t a0_m7607;
};
struct a0_s7660 {
a0_s1401 a0_m7605;
};
struct a0_s7659 {
int32_t a0_m7603;
};
struct a0_s7658 {
uint8_t* a0_m7601;
};
struct a0_s7646 {
int32_t a0_m7599;
};
struct a0_a7557 { uint64_t data[63]; };
struct a0_s892 {
a0_a7557 a0_m896;
uint32_t a0_m897;
};
struct a0_s7645 {
a0_s892 a0_m7597;
};
struct a0_s7633 {
int32_t a0_m7595;
};
struct a0_s7632 {
double a0_m7593;
};
struct a0_s7631 {
int32_t a0_m7589;
};
struct a0_s7630 {
a0_s2151* a0_m7587;
};
struct a0_s7629 {
int32_t a0_m7585;
};
struct a0_s7628 {
a0_s2146* a0_m7583;
};
struct a0_s7627 {
int32_t a0_m7581;
};
struct a0_s7626 {
a0_s2618* a0_m7579;
};
struct a0_s7625 {
int32_t a0_m7577;
};
struct a0_s7624 {
a0_s2168* a0_m7575;
};
struct a0_s7623 {
int32_t a0_m7573;
};
struct a0_s7622 {
a0_s2157* a0_m7571;
};
struct a0_s7621 {
int32_t a0_m7569;
};
struct a0_s7620 {
uint64_t a0_m7567;
};
struct a0_s7617 {
int32_t a0_m7565;
};
struct a0_a7546 { double data[6]; };
struct a0_a7548 { double data[12]; };
struct a0_s4697 {
uint32_t a0_m4699;
double a0_m4700;
a0_a7546 a0_m4703;
a0_a7546 a0_m4706;
a0_a7546 a0_m4709;
a0_a7548 a0_m4712;
};
struct a0_s7616 {
a0_s4697 a0_m7563;
};
struct a0_s7615 {
int32_t a0_m7561;
};
struct a0_s7614 {
a0_unit a0_m7559;
};
struct a0_a7613 { float data[18334]; };
struct a0_s685 {
double a0_m688;
double a0_m689;
};
struct a0_a7591 { a0_s685 data[4]; };
struct a0_s6270 {
double a0_m6272;
double a0_m6273;
double a0_m6274;
};
struct a0_s6265 {
double a0_m6267;
double a0_m6268;
double a0_m6269;
};
struct a0_s6259 {
uint8_t* a0_m6261;
uint32_t a0_m6262;
double a0_m6263;
double a0_m6264;
};
struct a0_s5550 {
double a0_m5552;
double a0_m5553;
};
struct a0_s4792 { uint32_t tag; union {
a0_s7616 v0;
a0_s7617 v1;
} payload; };
struct a0_s4104 { uint32_t tag; union {
a0_s7632 v0;
a0_s7633 v1;
} payload; };
struct a0_s3179 { uint32_t tag; union {
a0_s7630 v0;
a0_s7631 v1;
} payload; };
struct a0_s2805 { uint32_t tag; union {
a0_s7628 v0;
a0_s7629 v1;
} payload; };
struct a0_s2628 { uint32_t tag; union {
a0_s7626 v0;
a0_s7627 v1;
} payload; };
struct a0_s2618 {
a0_s2157* a0_m2620;
uint64_t a0_m2621;
void* a0_m2622;
};
struct a0_s2419 { uint32_t tag; union {
a0_s7624 v0;
a0_s7625 v1;
} payload; };
struct a0_s2224 { uint32_t tag; union {
a0_s7622 v0;
a0_s7623 v1;
} payload; };
struct a0_s2177 { uint32_t tag; union {
a0_s7620 v0;
a0_s7621 v1;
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
a0_s2140* a0_m7549;
uint64_t a0_m7550;
uint64_t a0_m7551;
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
a0_s7614 v0;
a0_s7615 v1;
} payload; };
struct a0_s1801 { uint32_t tag; union {
a0_s7662 v0;
a0_s7663 v1;
} payload; };
struct a0_s1788 {
uint8_t* a0_m1790;
uint64_t a0_m1791;
uint64_t a0_m1792;
uint64_t a0_m1793;
};
struct a0_s1409 { uint32_t tag; union {
a0_s7660 v0;
a0_s7661 v1;
} payload; };
struct a0_s1223 { uint32_t tag; union {
a0_s7658 v0;
a0_s7659 v1;
} payload; };
struct a0_s907 { uint32_t tag; union {
a0_s7645 v0;
a0_s7646 v1;
} payload; };
static double const a0_c4696 = 0x1.921fb54442d18p+2;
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
static uint32_t const a0_c5175 = (uint32_t)3ULL;
static uint32_t const a0_c5177 = (uint32_t)96ULL;
static uint32_t const a0_c5185 = (uint32_t)582ULL;
static double const a0_c5363 = 0x1p-1;
static double const a0_c5365 = 0x1.6147ae147ae14p+0;
static double const a0_c5367 = 0x1.4cccccccccccdp-1;
int32_t cw_glass_frame(double a0_v7396,float* a0_v7397,uint32_t a0_v7398);
int32_t cw_opening_frame(double a0_v7442,uint8_t* a0_v7443,uint32_t a0_v7444,uint32_t a0_v7445,double* a0_v7446);
extern double sin(double a0_v4690);
extern double cos(double a0_v4692);
extern double sqrt(double a0_v4694);
static double a0_f4713(double a0_v4714,double a0_v4715,double a0_v4716);
static double a0_f4734(double a0_v4735);
static a0_s1938 a0_f4753(a0_s2151* a0_v4754,int32_t a0_v4755,uint32_t a0_v4756,uint32_t a0_v4757,double a0_v4758);
static a0_s4792 a0_f4786(a0_s2151* a0_v4787,double a0_v4788,double a0_v4789,double a0_v4790,double a0_v4791);
static a0_s4792 a0_f5129(uint32_t a0_v5130,double a0_v5131,double a0_v5132,double a0_v5133,double a0_v5134);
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
static void a0_f3297(a0_s685* a0_v3298,uint64_t a0_v3299);
static a0_a7591 a0_f3325(a0_s2140 a0_v3326);
static void a0_f3545(a0_s2151* a0_v3546,a0_s2140 a0_v3547,uint64_t a0_v3548,uint64_t a0_v3549);
static void a0_f3836(a0_s2151* a0_v3837,a0_s2146* a0_v3838,uint64_t a0_v3839,double a0_v3840);
static bool a0_f3918(a0_s2151* a0_v3919);
static int32_t a0_f3971(a0_s2151* a0_v3972,a0_s2140 a0_v3973);
static int32_t a0_f3999(a0_s2151* a0_v4000,a0_s2140 a0_v4001,uint64_t a0_v4002,uint64_t a0_v4003);
static a0_s3179 a0_f4067(a0_s2146* a0_v4068,uint32_t a0_v4069);
static a0_s4104 a0_f4101(a0_s2151* a0_v4102,uint64_t a0_v4103);
static a0_s1938 a0_f4140(a0_s2151* a0_v4141,uint32_t* a0_v4142,uint32_t a0_v4143,double* a0_v4144,uint64_t a0_v4145);
static a0_s4104 a0_f4268(a0_s2151* a0_v4269,uint32_t a0_v4270,int32_t a0_v4271);
static a0_s4104 a0_f4468(a0_s2146* a0_v4469,uint64_t a0_v4470,uint32_t a0_v4471,int32_t a0_v4472,uint32_t a0_v4473);
static a0_s2805 a0_f4578(a0_s2146* a0_v4579,uint64_t a0_v4580,double a0_v4581);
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
extern double sin(double a0_v5171);
extern double cos(double a0_v5173);
static void a0_f5186(float* a0_v5189,a0_s4697* a0_v5191,double a0_v5192);
extern double exp(double a0_v5361);
static double a0_f5368(double a0_v5369,double a0_v5370,bool a0_v5371);
static void a0_f5426(double* a0_v5427,double a0_v5428,double a0_v5429,double a0_v5430,double a0_v5431,bool a0_v5432);
extern double sqrt(double a0_v6256);
extern double floor(double a0_v6258);
static uint8_t a0_f6275(uint8_t a0_v6276,uint32_t a0_v6277);
static void a0_f6294(a0_s6259* a0_v6296,int32_t a0_v6297,int32_t a0_v6298,a0_s6265 a0_v6299,double a0_v6300);
static a0_s6265 a0_f6469(uint32_t a0_v6470);
static a0_s6270 a0_f6549(a0_s6259* a0_v6550,float* a0_v6551);
static a0_s6270 a0_f6588(a0_s6270 a0_v6589,a0_s6270 a0_v6590,double a0_v6591);
static void a0_f6628(a0_s6259* a0_v6629,a0_s6270 a0_v6630,a0_s6270 a0_v6631,a0_s6265 a0_v6632,double a0_v6633);
static void a0_f6856(a0_s6259* a0_v6857,a0_s6270 a0_v6858,double a0_v6859);
static void a0_f6993(a0_s6259* a0_v6994,float* a0_v6995,uint32_t a0_v6996,double a0_v6997,uint32_t a0_v6998);
static int32_t a0_f7169(uint8_t* a0_v7170,uint32_t a0_v7171,double a0_v7172,double a0_v7173,uint32_t a0_v7174);
extern double sin(double a0_v5547);
extern double cos(double a0_v5549);
static a0_s5550 a0_f5554(double a0_v5555,double a0_v5556,double a0_v5557,double a0_v5558,double a0_v5559,double a0_v5560,double a0_v5561);
static a0_s5550 a0_f5609(double a0_v5610);
static a0_s5550 a0_f5889(double a0_v5890);
static void a0_f5941(float* a0_v5942,a0_s4697* a0_v5943,double* a0_v5944,uint32_t a0_v5945,uint32_t a0_v5946);
static a0_s2149 a0_f7945(void);
static void a0_f7957(a0_s2149* a0_v7977);
static bool a0_f7978(a0_s2149* a0_v8064,a0_s2140 a0_v8065);
static a0_s1797 a0_f8236(void);
static void a0_f8264(a0_s1797* a0_v8284);
static bool a0_f8300(a0_s1797* a0_v8386,a0_s1788 a0_v8387);
static void a0_f8442(a0_s2140* a0_v8478);
static bool a0_f8479(a0_s2149* a0_v8646,uint64_t a0_v8647);
static void a0_f8648(a0_s1788* a0_v8684);
static bool a0_f8685(a0_s1797* a0_v8852,uint64_t a0_v8853);
int32_t cw_glass_frame(double a0_v7396,float* a0_v7397,uint32_t a0_v7398) {
uint32_t a0_t7400 = a0_v7398;
uint32_t a0_t7401 = a0_c5185;
bool a0_t7402 = a0_t7400<a0_t7401;
if (a0_t7402) {
int32_t a0_t7404 = (int32_t)(1ULL);
return a0_t7404;
}
a0_s4697 a0_t7407;
{
uint32_t a0_t7410 = (uint32_t)(6ULL);
double a0_t7411 = a0_v7396;
double a0_t7412 = (double)(0.0);
double a0_t7413 = (double)(0.0);
double a0_t7414 = (double)(0.0);
a0_s4792 a0_t7409 = a0_f5129(a0_t7410,a0_t7411,a0_t7412,a0_t7413,a0_t7414);
a0_s4792 a0_v7668 = a0_t7409;
a0_s4792 a0_t7683 = a0_v7668;
uint32_t a0_t7681 = a0_t7683.tag;
uint32_t a0_t7682 = (uint32_t)(0ULL);
bool a0_t7684 = a0_t7681==a0_t7682;
if (a0_t7684) {
a0_s4792 a0_t7671 = a0_v7668;
a0_s4697 a0_t7670 = a0_t7671.payload.v0.a0_m7563;
a0_s4697 a0_v7672 = a0_t7670;
a0_s4697 a0_t7421 = a0_v7672;
a0_t7407 = a0_t7421;goto a0_yield7407;
}
{
a0_s4792 a0_t7675 = a0_v7668;
int32_t a0_t7674 = a0_t7675.payload.v1.a0_m7565;
int32_t a0_v7676 = a0_t7674;
{
int32_t a0_t7428 = a0_v7676;
return a0_t7428;
}
}
}
a0_yield7407:;
a0_s4697 a0_v7430 = a0_t7407;
float* a0_t7433 = a0_v7397;
void *a0_p7434 = (void*)&a0_v7430;
a0_s4697* a0_t7435 = a0_p7434;
a0_s4697* a0_t7436 = (a0_s4697*)a0_t7435;
double a0_t7437 = a0_v7396;
a0_f5186(a0_t7433,a0_t7436,a0_t7437);
a0_unit a0_t7432 = {};
int32_t a0_t7439 = (int32_t)(0ULL);
return a0_t7439;
}
int32_t cw_opening_frame(double a0_v7442,uint8_t* a0_v7443,uint32_t a0_v7444,uint32_t a0_v7445,double* a0_v7446) {
uint32_t a0_t7448 = a0_v7444;
uint32_t a0_t7449 = (uint32_t)(128ULL);
bool a0_t7450 = a0_t7448<a0_t7449;
bool a0_t7454 = a0_t7450;
if (!a0_t7454) {
uint32_t a0_t7451 = a0_v7444;
uint32_t a0_t7452 = (uint32_t)(1536ULL);
bool a0_t7453 = a0_t7451>a0_t7452;
a0_t7454 = a0_t7453;
}
bool a0_t7462 = a0_t7454;
if (!a0_t7462) {
uint32_t a0_t7455 = a0_v7445;
uint32_t a0_t7456 = a0_v7444;
uint32_t a0_t7457 = a0_v7444;
uint32_t a0_t7458 = (uint32_t)((uint64_t)a0_t7456*(uint64_t)a0_t7457);
uint32_t a0_t7459 = (uint32_t)(4ULL);
uint32_t a0_t7460 = (uint32_t)((uint64_t)a0_t7458*(uint64_t)a0_t7459);
bool a0_t7461 = a0_t7455<a0_t7460;
a0_t7462 = a0_t7461;
}
if (a0_t7462) {
int32_t a0_t7464 = (int32_t)(1ULL);
int32_t a0_t7465 = (int32_t)(0ULL-(uint64_t)a0_t7464);
return a0_t7465;
}
double a0_t7470 = a0_v7442;
double a0_t7471 = (double)(0.0);
bool a0_t7472 = true;
double a0_t7469 = a0_f5368(a0_t7470,a0_t7471,a0_t7472);
double a0_v7473 = a0_t7469;
double a0_t7474 = a0_v7473;
double a0_t7475 = (double)(1.0);
bool a0_t7476 = a0_t7474>=a0_t7475;
if (a0_t7476) {
int32_t a0_t7478 = (int32_t)(0ULL);
return a0_t7478;
}
double* a0_t7481 = a0_v7446;
int64_t a0_t7482 = (int64_t)(0ULL);
void *a0_p7483 = (uint8_t*)a0_t7481 + (intptr_t)a0_t7482 * (intptr_t)sizeof(double);
double a0_t7486 = a0_v7442;
double a0_t7487 = (double)(0.16);
double a0_t7488 = a0_t7486/a0_t7487;
double a0_t7485 = a0_f4734(a0_t7488);
double a0_t7489 = (double)(1.0);
double a0_t7492 = a0_v7473;
double a0_t7493 = (double)(0.31);
double a0_t7494 = a0_t7492-a0_t7493;
double a0_t7495 = (double)(0.69);
double a0_t7496 = a0_t7494/a0_t7495;
double a0_t7491 = a0_f4734(a0_t7496);
double a0_t7497 = a0_t7489-a0_t7491;
double a0_t7498 = a0_t7485*a0_t7497;
__builtin_memcpy(a0_p7483,&a0_t7498,sizeof(a0_t7498));
double* a0_t7500 = a0_v7446;
int64_t a0_t7501 = (int64_t)(1ULL);
void *a0_p7502 = (uint8_t*)a0_t7500 + (intptr_t)a0_t7501 * (intptr_t)sizeof(double);
double a0_t7505 = a0_v7442;
double a0_t7506 = (double)(0.36);
double a0_t7507 = a0_t7505/a0_t7506;
double a0_t7504 = a0_f4734(a0_t7507);
double a0_t7508 = (double)(1.0);
double a0_t7511 = a0_v7473;
double a0_t7512 = (double)(0.55);
double a0_t7513 = a0_t7511/a0_t7512;
double a0_t7510 = a0_f4734(a0_t7513);
double a0_t7514 = a0_t7508-a0_t7510;
double a0_t7515 = a0_t7504*a0_t7514;
__builtin_memcpy(a0_p7502,&a0_t7515,sizeof(a0_t7515));
double* a0_t7517 = a0_v7446;
int64_t a0_t7518 = (int64_t)(2ULL);
void *a0_p7519 = (uint8_t*)a0_t7517 + (intptr_t)a0_t7518 * (intptr_t)sizeof(double);
double a0_t7522 = a0_v7473;
double a0_t7523 = (double)(0.22);
double a0_t7524 = a0_t7522-a0_t7523;
double a0_t7525 = (double)(0.78);
double a0_t7526 = a0_t7524/a0_t7525;
double a0_t7521 = a0_f4734(a0_t7526);
__builtin_memcpy(a0_p7519,&a0_t7521,sizeof(a0_t7521));
uint8_t* a0_t7530 = a0_v7443;
uint32_t a0_t7531 = a0_v7444;
double a0_t7532 = a0_v7442;
double a0_t7533 = a0_v7473;
uint32_t a0_t7534 = (uint32_t)(6ULL);
int32_t a0_t7529 = a0_f7169(a0_t7530,a0_t7531,a0_t7532,a0_t7533,a0_t7534);
int32_t a0_t7535 = (int32_t)(0ULL);
bool a0_t7536 = a0_t7529!=a0_t7535;
if (a0_t7536) {
int32_t a0_t7538 = (int32_t)(1ULL);
int32_t a0_t7539 = (int32_t)(0ULL-(uint64_t)a0_t7538);
return a0_t7539;
}
int32_t a0_t7542 = (int32_t)(1ULL);
return a0_t7542;
}
static double a0_f4713(double a0_v4714,double a0_v4715,double a0_v4716) {
double a0_t4718 = a0_v4714;
double a0_t4719 = a0_v4715;
bool a0_t4720 = a0_t4718<a0_t4719;
if (a0_t4720) {
double a0_t4722 = a0_v4715;
return a0_t4722;
}
double a0_t4725 = a0_v4714;
double a0_t4726 = a0_v4716;
bool a0_t4727 = a0_t4725>a0_t4726;
if (a0_t4727) {
double a0_t4729 = a0_v4716;
return a0_t4729;
}
double a0_t4732 = a0_v4714;
return a0_t4732;
}
static double a0_f4734(double a0_v4735) {
double a0_t4739 = a0_v4735;
double a0_t4740 = (double)(0.0);
double a0_t4741 = (double)(1.0);
double a0_t4738 = a0_f4713(a0_t4739,a0_t4740,a0_t4741);
double a0_v4742 = a0_t4738;
double a0_t4743 = a0_v4742;
double a0_t4744 = a0_v4742;
double a0_t4745 = a0_t4743*a0_t4744;
double a0_t4746 = (double)(3.0);
double a0_t4747 = (double)(2.0);
double a0_t4748 = a0_v4742;
double a0_t4749 = a0_t4747*a0_t4748;
double a0_t4750 = a0_t4746-a0_t4749;
double a0_t4751 = a0_t4745*a0_t4750;
return a0_t4751;
}
static a0_s1938 a0_f4753(a0_s2151* a0_v4754,int32_t a0_v4755,uint32_t a0_v4756,uint32_t a0_v4757,double a0_v4758) {
a0_s2151* a0_t4762 = a0_v4754;
int32_t a0_t4765 = a0_v4755;
uint32_t a0_t4767 = a0_v4756;
uint32_t a0_t4769 = a0_v4757;
double a0_t4771 = a0_v4758;
a0_s2140 a0_t4763;
a0_t4763.a0_m2142 = a0_t4765;
a0_t4763.a0_m2143 = a0_t4767;
a0_t4763.a0_m2144 = a0_t4769;
a0_t4763.a0_m2145 = a0_t4771;
int32_t a0_t4761 = a0_f3971(a0_t4762,a0_t4763);
int32_t a0_v4772 = a0_t4761;
int32_t a0_t4773 = a0_v4772;
int32_t a0_t4774 = (int32_t)(0ULL);
bool a0_t4775 = a0_t4773!=a0_t4774;
if (a0_t4775) {
int32_t a0_t4779 = a0_v4772;
a0_s1938 a0_t4778;__builtin_memset(&a0_t4778,0,sizeof(a0_t4778));
a0_t4778.tag=1U;
a0_t4778.payload.v1.a0_m7561=a0_t4779;
return a0_t4778;
}
a0_unit a0_t4784 = {};
a0_s1938 a0_t4783;__builtin_memset(&a0_t4783,0,sizeof(a0_t4783));
a0_t4783.tag=0U;
a0_t4783.payload.v0.a0_m7559=a0_t4784;
return a0_t4783;
}
static a0_s4792 a0_f4786(a0_s2151* a0_v4787,double a0_v4788,double a0_v4789,double a0_v4790,double a0_v4791) {
a0_s2151* a0_t4794 = a0_v4787;
void *a0_p4795 = (uint8_t*)a0_t4794 + 0ULL;
uint32_t a0_t4795;
__builtin_memcpy(&a0_t4795,a0_p4795,sizeof(a0_t4795));
uint32_t a0_v4796 = a0_t4795;
uint32_t a0_t4797 = (uint32_t)(0ULL);
uint32_t a0_v4798 = a0_t4797;
while (true) {
uint32_t a0_t4799 = a0_v4798;
uint32_t a0_t4800 = a0_v4796;
bool a0_t4801 = a0_t4799<a0_t4800;
if (!a0_t4801) break;
{
uint32_t a0_t4803 = a0_v4798;
double a0_t4804 = (double)a0_t4803;
double a0_v4805 = a0_t4804;
double a0_t4806 = a0_v4788;
double a0_t4807 = (double)(0.41);
double a0_t4808 = (double)(0.067);
double a0_t4809 = a0_v4805;
double a0_t4810 = a0_t4808*a0_t4809;
double a0_t4811 = a0_t4807+a0_t4810;
double a0_t4812 = a0_t4806*a0_t4811;
double a0_t4813 = (double)(1.79);
double a0_t4814 = a0_v4805;
double a0_t4815 = a0_t4813*a0_t4814;
double a0_t4816 = a0_t4812+a0_t4815;
double a0_t4817 = a0_v4789;
double a0_t4818 = (double)(0.41);
double a0_t4819 = a0_t4817*a0_t4818;
double a0_t4820 = a0_t4816+a0_t4819;
double a0_v4821 = a0_t4820;
a0_unit a0_t4839 = {};
{
a0_s2151* a0_t4824 = a0_v4787;
int32_t a0_t4825 = a0_c2113;
uint32_t a0_t4826 = a0_v4798;
uint32_t a0_t4827 = (uint32_t)(0ULL);
double a0_t4828 = (double)(1.26);
double a0_t4829 = (double)(0.92);
double a0_t4832 = a0_v4821;
double a0_t4831 = sin(a0_t4832);
double a0_t4833 = a0_t4829*a0_t4831;
double a0_t4834 = a0_t4828+a0_t4833;
double a0_t4835 = a0_v4791;
double a0_t4836 = (double)(0.34);
double a0_t4837 = a0_t4835*a0_t4836;
double a0_t4838 = a0_t4834+a0_t4837;
a0_s1938 a0_t4823 = a0_f4753(a0_t4824,a0_t4825,a0_t4826,a0_t4827,a0_t4838);
a0_s1938 a0_v7689 = a0_t4823;
a0_s1938 a0_t7698 = a0_v7689;
uint32_t a0_t7695 = a0_t7698.tag;
uint32_t a0_t7696 = (uint32_t)(1ULL);
bool a0_t7697 = a0_t7695==a0_t7696;
if (a0_t7697) {
a0_s1938 a0_t7701 = a0_v7689;
int32_t a0_t7700 = a0_t7701.payload.v1.a0_m7561;
a0_s4792 a0_t7692;__builtin_memset(&a0_t7692,0,sizeof(a0_t7692));
a0_t7692.tag=1U;
a0_t7692.payload.v1.a0_m7565=a0_t7700;
return a0_t7692;
}
a0_s1938 a0_t7703 = a0_v7689;
a0_unit a0_t7702 = a0_t7703.payload.v0.a0_m7559;
goto a0_yield4839;
}
a0_yield4839:;
a0_unit a0_t4862 = {};
{
a0_s2151* a0_t4843 = a0_v4787;
int32_t a0_t4844 = a0_c2115;
uint32_t a0_t4845 = a0_v4798;
uint32_t a0_t4846 = (uint32_t)(0ULL);
double a0_t4847 = (double)(0.69);
double a0_t4848 = a0_v4805;
double a0_t4849 = a0_t4847*a0_t4848;
double a0_t4850 = (double)(0.85);
double a0_t4853 = (double)(1.13);
double a0_t4854 = a0_v4821;
double a0_t4855 = a0_t4853*a0_t4854;
double a0_t4852 = cos(a0_t4855);
double a0_t4856 = a0_t4850*a0_t4852;
double a0_t4857 = a0_t4849+a0_t4856;
double a0_t4858 = a0_v4790;
double a0_t4859 = (double)(0.52);
double a0_t4860 = a0_t4858*a0_t4859;
double a0_t4861 = a0_t4857+a0_t4860;
a0_s1938 a0_t4842 = a0_f4753(a0_t4843,a0_t4844,a0_t4845,a0_t4846,a0_t4861);
a0_s1938 a0_v7704 = a0_t4842;
a0_s1938 a0_t7713 = a0_v7704;
uint32_t a0_t7710 = a0_t7713.tag;
uint32_t a0_t7711 = (uint32_t)(1ULL);
bool a0_t7712 = a0_t7710==a0_t7711;
if (a0_t7712) {
a0_s1938 a0_t7716 = a0_v7704;
int32_t a0_t7715 = a0_t7716.payload.v1.a0_m7561;
a0_s4792 a0_t7707;__builtin_memset(&a0_t7707,0,sizeof(a0_t7707));
a0_t7707.tag=1U;
a0_t7707.payload.v1.a0_m7565=a0_t7715;
return a0_t7707;
}
a0_s1938 a0_t7718 = a0_v7704;
a0_unit a0_t7717 = a0_t7718.payload.v0.a0_m7559;
goto a0_yield4862;
}
a0_yield4862:;
void *a0_p4864 = (void*)&a0_v4798;
uint32_t a0_t4864;
__builtin_memcpy(&a0_t4864,a0_p4864,sizeof(a0_t4864));
uint32_t a0_t4865 = (uint32_t)(1ULL);
uint32_t a0_t4866 = (uint32_t)((uint64_t)a0_t4864+(uint64_t)a0_t4865);
__builtin_memcpy(a0_p4864,&a0_t4866,sizeof(a0_t4866));
}
}
void *a0_p4868 = (void*)&a0_v4798;
uint32_t a0_t4869 = (uint32_t)(1ULL);
__builtin_memcpy(a0_p4868,&a0_t4869,sizeof(a0_t4869));
while (true) {
uint32_t a0_t4871 = a0_v4798;
uint32_t a0_t4872 = a0_v4796;
bool a0_t4873 = a0_t4871<a0_t4872;
if (!a0_t4873) break;
{
int32_t a0_t4875;
uint32_t a0_t4876 = a0_v4798;
uint32_t a0_t4877 = (uint32_t)(1ULL);
uint32_t a0_t4878 = a0_t4876&a0_t4877;
uint32_t a0_t4879 = (uint32_t)(1ULL);
bool a0_t4880 = a0_t4878==a0_t4879;
if (a0_t4880) {
int32_t a0_t4882 = a0_c2117;
a0_t4875 = a0_t4882;goto a0_yield4875;
}
else {
{
int32_t a0_t4886 = a0_c2119;
a0_t4875 = a0_t4886;goto a0_yield4875;
}
}
a0_yield4875:;
int32_t a0_v4888 = a0_t4875;
a0_unit a0_t4898 = {};
{
a0_s2151* a0_t4891 = a0_v4787;
int32_t a0_t4892 = a0_v4888;
uint32_t a0_t4893 = a0_v4798;
uint32_t a0_t4894 = a0_v4798;
uint32_t a0_t4895 = (uint32_t)(1ULL);
uint32_t a0_t4896 = (uint32_t)((uint64_t)a0_t4894-(uint64_t)a0_t4895);
double a0_t4897 = (double)(0.0);
a0_s1938 a0_t4890 = a0_f4753(a0_t4891,a0_t4892,a0_t4893,a0_t4896,a0_t4897);
a0_s1938 a0_v7720 = a0_t4890;
a0_s1938 a0_t7729 = a0_v7720;
uint32_t a0_t7726 = a0_t7729.tag;
uint32_t a0_t7727 = (uint32_t)(1ULL);
bool a0_t7728 = a0_t7726==a0_t7727;
if (a0_t7728) {
a0_s1938 a0_t7732 = a0_v7720;
int32_t a0_t7731 = a0_t7732.payload.v1.a0_m7561;
a0_s4792 a0_t7723;__builtin_memset(&a0_t7723,0,sizeof(a0_t7723));
a0_t7723.tag=1U;
a0_t7723.payload.v1.a0_m7565=a0_t7731;
return a0_t7723;
}
a0_s1938 a0_t7734 = a0_v7720;
a0_unit a0_t7733 = a0_t7734.payload.v0.a0_m7559;
goto a0_yield4898;
}
a0_yield4898:;
void *a0_p4900 = (void*)&a0_v4798;
uint32_t a0_t4900;
__builtin_memcpy(&a0_t4900,a0_p4900,sizeof(a0_t4900));
uint32_t a0_t4901 = (uint32_t)(1ULL);
uint32_t a0_t4902 = (uint32_t)((uint64_t)a0_t4900+(uint64_t)a0_t4901);
__builtin_memcpy(a0_p4900,&a0_t4902,sizeof(a0_t4902));
}
}
uint32_t a0_t4904 = a0_v4796;
uint32_t a0_t4905 = (uint32_t)(2ULL);
bool a0_t4906 = a0_t4904>a0_t4905;
if (a0_t4906) {
a0_unit a0_t4917 = {};
{
a0_s2151* a0_t4910 = a0_v4787;
int32_t a0_t4911 = a0_c2119;
uint32_t a0_t4912 = (uint32_t)(0ULL);
uint32_t a0_t4913 = a0_v4796;
uint32_t a0_t4914 = (uint32_t)(1ULL);
uint32_t a0_t4915 = (uint32_t)((uint64_t)a0_t4913-(uint64_t)a0_t4914);
double a0_t4916 = (double)(0.0);
a0_s1938 a0_t4909 = a0_f4753(a0_t4910,a0_t4911,a0_t4912,a0_t4915,a0_t4916);
a0_s1938 a0_v7736 = a0_t4909;
a0_s1938 a0_t7745 = a0_v7736;
uint32_t a0_t7742 = a0_t7745.tag;
uint32_t a0_t7743 = (uint32_t)(1ULL);
bool a0_t7744 = a0_t7742==a0_t7743;
if (a0_t7744) {
a0_s1938 a0_t7748 = a0_v7736;
int32_t a0_t7747 = a0_t7748.payload.v1.a0_m7561;
a0_s4792 a0_t7739;__builtin_memset(&a0_t7739,0,sizeof(a0_t7739));
a0_t7739.tag=1U;
a0_t7739.payload.v1.a0_m7565=a0_t7747;
return a0_t7739;
}
a0_s1938 a0_t7750 = a0_v7736;
a0_unit a0_t7749 = a0_t7750.payload.v0.a0_m7559;
goto a0_yield4917;
}
a0_yield4917:;
}
uint32_t a0_t4922 = a0_v4796;
double a0_t4924 = (double)(0.0);
double a0_t4927 = (double)(0.0);
a0_a7546 a0_t4926;
for(uint64_t a0_i4926=0;a0_i4926<6ULL;a0_i4926++){a0_t4926.data[a0_i4926]=a0_t4927;}
double a0_t4931 = (double)(0.0);
a0_a7546 a0_t4930;
for(uint64_t a0_i4930=0;a0_i4930<6ULL;a0_i4930++){a0_t4930.data[a0_i4930]=a0_t4931;}
double a0_t4935 = (double)(0.0);
a0_a7546 a0_t4934;
for(uint64_t a0_i4934=0;a0_i4934<6ULL;a0_i4934++){a0_t4934.data[a0_i4934]=a0_t4935;}
double a0_t4939 = (double)(0.0);
a0_a7548 a0_t4938;
for(uint64_t a0_i4938=0;a0_i4938<12ULL;a0_i4938++){a0_t4938.data[a0_i4938]=a0_t4939;}
a0_s4697 a0_t4920;
a0_t4920.a0_m4699 = a0_t4922;
a0_t4920.a0_m4700 = a0_t4924;
a0_t4920.a0_m4703 = a0_t4926;
a0_t4920.a0_m4706 = a0_t4930;
a0_t4920.a0_m4709 = a0_t4934;
a0_t4920.a0_m4712 = a0_t4938;
a0_s4697 a0_v4941 = a0_t4920;
void *a0_p4942 = (void*)&a0_v4798;
uint32_t a0_t4943 = (uint32_t)(0ULL);
__builtin_memcpy(a0_p4942,&a0_t4943,sizeof(a0_t4943));
while (true) {
uint32_t a0_t4945 = a0_v4798;
uint32_t a0_t4946 = a0_v4796;
bool a0_t4947 = a0_t4945<a0_t4946;
if (!a0_t4947) break;
{
a0_unit a0_t4971 = {};
{
a0_s2151* a0_t4951 = a0_v4787;
int32_t a0_t4952 = a0_c2111;
uint32_t a0_t4953 = a0_v4798;
uint32_t a0_t4954 = (uint32_t)(0ULL);
double a0_t4955 = (double)(0.56);
double a0_t4958 = (double)(0.53);
double a0_t4959 = a0_v4788;
double a0_t4960 = a0_t4958*a0_t4959;
uint32_t a0_t4961 = a0_v4798;
double a0_t4962 = (double)a0_t4961;
double a0_t4963 = a0_t4960+a0_t4962;
double a0_t4964 = a0_v4790;
double a0_t4965 = a0_t4963+a0_t4964;
double a0_t4957 = sin(a0_t4965);
double a0_t4966 = a0_t4955*a0_t4957;
double a0_t4967 = (double)(0.31);
double a0_t4968 = a0_v4791;
double a0_t4969 = a0_t4967*a0_t4968;
double a0_t4970 = a0_t4966+a0_t4969;
a0_s1938 a0_t4950 = a0_f4753(a0_t4951,a0_t4952,a0_t4953,a0_t4954,a0_t4970);
a0_s1938 a0_v7751 = a0_t4950;
a0_s1938 a0_t7760 = a0_v7751;
uint32_t a0_t7757 = a0_t7760.tag;
uint32_t a0_t7758 = (uint32_t)(1ULL);
bool a0_t7759 = a0_t7757==a0_t7758;
if (a0_t7759) {
a0_s1938 a0_t7763 = a0_v7751;
int32_t a0_t7762 = a0_t7763.payload.v1.a0_m7561;
a0_s4792 a0_t7754;__builtin_memset(&a0_t7754,0,sizeof(a0_t7754));
a0_t7754.tag=1U;
a0_t7754.payload.v1.a0_m7565=a0_t7762;
return a0_t7754;
}
a0_s1938 a0_t7765 = a0_v7751;
a0_unit a0_t7764 = a0_t7765.payload.v0.a0_m7559;
goto a0_yield4971;
}
a0_yield4971:;
a0_unit a0_t4993 = {};
{
a0_s2151* a0_t4975 = a0_v4787;
int32_t a0_t4976 = a0_c2113;
uint32_t a0_t4977 = a0_v4798;
uint32_t a0_t4978 = (uint32_t)(0ULL);
double a0_t4979 = (double)(0.47);
double a0_t4982 = (double)(0.36);
double a0_t4983 = a0_v4788;
double a0_t4984 = a0_t4982*a0_t4983;
double a0_t4985 = (double)(1.3);
uint32_t a0_t4986 = a0_v4798;
double a0_t4987 = (double)a0_t4986;
double a0_t4988 = a0_t4985*a0_t4987;
double a0_t4989 = a0_t4984+a0_t4988;
double a0_t4990 = a0_v4789;
double a0_t4991 = a0_t4989-a0_t4990;
double a0_t4981 = cos(a0_t4991);
double a0_t4992 = a0_t4979*a0_t4981;
a0_s1938 a0_t4974 = a0_f4753(a0_t4975,a0_t4976,a0_t4977,a0_t4978,a0_t4992);
a0_s1938 a0_v7766 = a0_t4974;
a0_s1938 a0_t7775 = a0_v7766;
uint32_t a0_t7772 = a0_t7775.tag;
uint32_t a0_t7773 = (uint32_t)(1ULL);
bool a0_t7774 = a0_t7772==a0_t7773;
if (a0_t7774) {
a0_s1938 a0_t7778 = a0_v7766;
int32_t a0_t7777 = a0_t7778.payload.v1.a0_m7561;
a0_s4792 a0_t7769;__builtin_memset(&a0_t7769,0,sizeof(a0_t7769));
a0_t7769.tag=1U;
a0_t7769.payload.v1.a0_m7565=a0_t7777;
return a0_t7769;
}
a0_s1938 a0_t7780 = a0_v7766;
a0_unit a0_t7779 = a0_t7780.payload.v0.a0_m7559;
goto a0_yield4993;
}
a0_yield4993:;
void *a0_p4995 = (void*)&a0_v4941;
void *a0_p4996 = (uint8_t*)a0_p4995 + 16ULL;
uint32_t a0_t4997 = a0_v4798;
if((uint64_t)a0_t4997>=6ULL)__builtin_trap();
void *a0_p4998 = (uint8_t*)a0_p4996 + (intptr_t)a0_t4997 * (intptr_t)sizeof(double);
double a0_t5004;
{
a0_s2151* a0_t5001 = a0_v4787;
uint32_t a0_t5002 = a0_v4798;
int32_t a0_t5003 = (int32_t)(0ULL);
a0_s4104 a0_t5000 = a0_f4268(a0_t5001,a0_t5002,a0_t5003);
a0_s4104 a0_v7781 = a0_t5000;
a0_s4104 a0_t7790 = a0_v7781;
uint32_t a0_t7787 = a0_t7790.tag;
uint32_t a0_t7788 = (uint32_t)(1ULL);
bool a0_t7789 = a0_t7787==a0_t7788;
if (a0_t7789) {
a0_s4104 a0_t7793 = a0_v7781;
int32_t a0_t7792 = a0_t7793.payload.v1.a0_m7595;
a0_s4792 a0_t7784;__builtin_memset(&a0_t7784,0,sizeof(a0_t7784));
a0_t7784.tag=1U;
a0_t7784.payload.v1.a0_m7565=a0_t7792;
return a0_t7784;
}
a0_s4104 a0_t7795 = a0_v7781;
double a0_t7794 = a0_t7795.payload.v0.a0_m7593;
a0_t5004 = a0_t7794;goto a0_yield5004;
}
a0_yield5004:;
__builtin_memcpy(a0_p4998,&a0_t5004,sizeof(a0_t5004));
void *a0_p5006 = (void*)&a0_v4941;
void *a0_p5007 = (uint8_t*)a0_p5006 + 64ULL;
uint32_t a0_t5008 = a0_v4798;
if((uint64_t)a0_t5008>=6ULL)__builtin_trap();
void *a0_p5009 = (uint8_t*)a0_p5007 + (intptr_t)a0_t5008 * (intptr_t)sizeof(double);
double a0_t5015;
{
a0_s2151* a0_t5012 = a0_v4787;
uint32_t a0_t5013 = a0_v4798;
int32_t a0_t5014 = (int32_t)(1ULL);
a0_s4104 a0_t5011 = a0_f4268(a0_t5012,a0_t5013,a0_t5014);
a0_s4104 a0_v7796 = a0_t5011;
a0_s4104 a0_t7805 = a0_v7796;
uint32_t a0_t7802 = a0_t7805.tag;
uint32_t a0_t7803 = (uint32_t)(1ULL);
bool a0_t7804 = a0_t7802==a0_t7803;
if (a0_t7804) {
a0_s4104 a0_t7808 = a0_v7796;
int32_t a0_t7807 = a0_t7808.payload.v1.a0_m7595;
a0_s4792 a0_t7799;__builtin_memset(&a0_t7799,0,sizeof(a0_t7799));
a0_t7799.tag=1U;
a0_t7799.payload.v1.a0_m7565=a0_t7807;
return a0_t7799;
}
a0_s4104 a0_t7810 = a0_v7796;
double a0_t7809 = a0_t7810.payload.v0.a0_m7593;
a0_t5015 = a0_t7809;goto a0_yield5015;
}
a0_yield5015:;
__builtin_memcpy(a0_p5009,&a0_t5015,sizeof(a0_t5015));
void *a0_p5017 = (void*)&a0_v4941;
void *a0_p5018 = (uint8_t*)a0_p5017 + 112ULL;
uint32_t a0_t5019 = a0_v4798;
if((uint64_t)a0_t5019>=6ULL)__builtin_trap();
void *a0_p5020 = (uint8_t*)a0_p5018 + (intptr_t)a0_t5019 * (intptr_t)sizeof(double);
double a0_t5026;
{
a0_s2151* a0_t5023 = a0_v4787;
uint32_t a0_t5024 = a0_v4798;
int32_t a0_t5025 = (int32_t)(2ULL);
a0_s4104 a0_t5022 = a0_f4268(a0_t5023,a0_t5024,a0_t5025);
a0_s4104 a0_v7811 = a0_t5022;
a0_s4104 a0_t7820 = a0_v7811;
uint32_t a0_t7817 = a0_t7820.tag;
uint32_t a0_t7818 = (uint32_t)(1ULL);
bool a0_t7819 = a0_t7817==a0_t7818;
if (a0_t7819) {
a0_s4104 a0_t7823 = a0_v7811;
int32_t a0_t7822 = a0_t7823.payload.v1.a0_m7595;
a0_s4792 a0_t7814;__builtin_memset(&a0_t7814,0,sizeof(a0_t7814));
a0_t7814.tag=1U;
a0_t7814.payload.v1.a0_m7565=a0_t7822;
return a0_t7814;
}
a0_s4104 a0_t7825 = a0_v7811;
double a0_t7824 = a0_t7825.payload.v0.a0_m7593;
a0_t5026 = a0_t7824;goto a0_yield5026;
}
a0_yield5026:;
__builtin_memcpy(a0_p5020,&a0_t5026,sizeof(a0_t5026));
void *a0_p5028 = (void*)&a0_v4798;
uint32_t a0_t5028;
__builtin_memcpy(&a0_t5028,a0_p5028,sizeof(a0_t5028));
uint32_t a0_t5029 = (uint32_t)(1ULL);
uint32_t a0_t5030 = (uint32_t)((uint64_t)a0_t5028+(uint64_t)a0_t5029);
__builtin_memcpy(a0_p5028,&a0_t5030,sizeof(a0_t5030));
}
}
uint64_t a0_t5032 = (uint64_t)(0ULL);
uint64_t a0_v5033 = a0_t5032;
while (true) {
uint64_t a0_t5034 = a0_v5033;
a0_s2151* a0_t5035 = a0_v4787;
void *a0_p5036 = (uint8_t*)a0_t5035 + 8ULL;
uint64_t a0_t5036;
__builtin_memcpy(&a0_t5036,a0_p5036,sizeof(a0_t5036));
bool a0_t5037 = a0_t5034<a0_t5036;
if (!a0_t5037) break;
{
void *a0_p5039 = (void*)&a0_v4941;
void *a0_p5040 = (uint8_t*)a0_p5039 + 8ULL;
double a0_t5040;
__builtin_memcpy(&a0_t5040,a0_p5040,sizeof(a0_t5040));
a0_s2151* a0_t5043 = a0_v4787;
void *a0_p5044 = (uint8_t*)a0_t5043 + 16ULL;
a0_s685* a0_t5044;
__builtin_memcpy(&a0_t5044,a0_p5044,sizeof(a0_t5044));
uint64_t a0_t5045 = a0_v5033;
void *a0_p5046 = (uint8_t*)a0_t5044 + (intptr_t)a0_t5045 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t5046;
__builtin_memcpy(&a0_t5046,a0_p5046,sizeof(a0_t5046));
double a0_t5042 = a0_f789(a0_t5046);
double a0_t5047 = a0_t5040+a0_t5042;
__builtin_memcpy(a0_p5040,&a0_t5047,sizeof(a0_t5047));
void *a0_p5048 = (void*)&a0_v5033;
uint64_t a0_t5048;
__builtin_memcpy(&a0_t5048,a0_p5048,sizeof(a0_t5048));
uint64_t a0_t5049 = (uint64_t)(1ULL);
uint64_t a0_t5050 = (uint64_t)((uint64_t)a0_t5048+(uint64_t)a0_t5049);
__builtin_memcpy(a0_p5048,&a0_t5050,sizeof(a0_t5050));
}
}
a0_s4697 a0_t5052 = a0_v4941;
double a0_t5053 = a0_t5052.a0_m4700;
double a0_t5054 = (double)(0.99999999);
bool a0_t5055 = a0_t5053>=a0_t5054;
bool a0_t5060 = a0_t5055;
if (a0_t5060) {
a0_s4697 a0_t5056 = a0_v4941;
double a0_t5057 = a0_t5056.a0_m4700;
double a0_t5058 = (double)(1.00000001);
bool a0_t5059 = a0_t5057<=a0_t5058;
a0_t5060 = a0_t5059;
}
bool a0_t5061 = !a0_t5060;
if (a0_t5061) {
int32_t a0_t5065 = (int32_t)(406ULL);
a0_s4792 a0_t5064;__builtin_memset(&a0_t5064,0,sizeof(a0_t5064));
a0_t5064.tag=1U;
a0_t5064.payload.v1.a0_m7565=a0_t5065;
return a0_t5064;
}
void *a0_p5068 = (void*)&a0_v4798;
uint32_t a0_t5069 = (uint32_t)(0ULL);
__builtin_memcpy(a0_p5068,&a0_t5069,sizeof(a0_t5069));
while (true) {
uint32_t a0_t5071 = a0_v4798;
uint32_t a0_t5072 = (uint32_t)(12ULL);
bool a0_t5073 = a0_t5071<a0_t5072;
if (!a0_t5073) break;
{
uint32_t a0_t5075 = a0_v4798;
uint32_t a0_t5076 = a0_v4796;
uint32_t a0_t5077 = (uint32_t)a0_udiv(a0_t5075,a0_t5076,32,1);
uint32_t a0_v5078 = a0_t5077;
uint32_t a0_t5079 = a0_v4798;
uint32_t a0_t5080 = (uint32_t)(1ULL);
uint32_t a0_t5081 = (uint32_t)((uint64_t)a0_t5079+(uint64_t)a0_t5080);
uint32_t a0_t5082 = a0_v4796;
uint32_t a0_t5083 = (uint32_t)a0_udiv(a0_t5081,a0_t5082,32,1);
uint32_t a0_v5084 = a0_t5083;
double a0_t5085 = (double)(0.91);
uint32_t a0_t5086 = a0_v4798;
double a0_t5087 = (double)a0_t5086;
double a0_t5088 = a0_t5085*a0_t5087;
double a0_v5089 = a0_t5088;
void *a0_p5090 = (void*)&a0_v4941;
void *a0_p5091 = (uint8_t*)a0_p5090 + 160ULL;
uint32_t a0_t5092 = a0_v4798;
if((uint64_t)a0_t5092>=12ULL)__builtin_trap();
void *a0_p5093 = (uint8_t*)a0_p5091 + (intptr_t)a0_t5092 * (intptr_t)sizeof(double);
double a0_t5094 = (double)(0.72);
void *a0_p5095 = (void*)&a0_v4941;
void *a0_p5096 = (uint8_t*)a0_p5095 + 16ULL;
uint32_t a0_t5097 = a0_v5078;
if((uint64_t)a0_t5097>=6ULL)__builtin_trap();
void *a0_p5098 = (uint8_t*)a0_p5096 + (intptr_t)a0_t5097 * (intptr_t)sizeof(double);
double a0_t5098;
__builtin_memcpy(&a0_t5098,a0_p5098,sizeof(a0_t5098));
double a0_t5099 = a0_t5094*a0_t5098;
double a0_t5100 = (double)(0.50);
void *a0_p5101 = (void*)&a0_v4941;
void *a0_p5102 = (uint8_t*)a0_p5101 + 64ULL;
uint32_t a0_t5103 = a0_v5084;
if((uint64_t)a0_t5103>=6ULL)__builtin_trap();
void *a0_p5104 = (uint8_t*)a0_p5102 + (intptr_t)a0_t5103 * (intptr_t)sizeof(double);
double a0_t5104;
__builtin_memcpy(&a0_t5104,a0_p5104,sizeof(a0_t5104));
double a0_t5107 = a0_v5089;
double a0_t5106 = cos(a0_t5107);
double a0_t5108 = a0_t5104*a0_t5106;
void *a0_p5109 = (void*)&a0_v4941;
void *a0_p5110 = (uint8_t*)a0_p5109 + 112ULL;
uint32_t a0_t5111 = a0_v5084;
if((uint64_t)a0_t5111>=6ULL)__builtin_trap();
void *a0_p5112 = (uint8_t*)a0_p5110 + (intptr_t)a0_t5111 * (intptr_t)sizeof(double);
double a0_t5112;
__builtin_memcpy(&a0_t5112,a0_p5112,sizeof(a0_t5112));
double a0_t5115 = a0_v5089;
double a0_t5114 = sin(a0_t5115);
double a0_t5116 = a0_t5112*a0_t5114;
double a0_t5117 = a0_t5108+a0_t5116;
double a0_t5118 = a0_t5100*a0_t5117;
double a0_t5119 = a0_t5099+a0_t5118;
__builtin_memcpy(a0_p5093,&a0_t5119,sizeof(a0_t5119));
void *a0_p5121 = (void*)&a0_v4798;
uint32_t a0_t5121;
__builtin_memcpy(&a0_t5121,a0_p5121,sizeof(a0_t5121));
uint32_t a0_t5122 = (uint32_t)(1ULL);
uint32_t a0_t5123 = (uint32_t)((uint64_t)a0_t5121+(uint64_t)a0_t5122);
__builtin_memcpy(a0_p5121,&a0_t5123,sizeof(a0_t5123));
}
}
a0_s4697 a0_t5127 = a0_v4941;
a0_s4792 a0_t5126;__builtin_memset(&a0_t5126,0,sizeof(a0_t5126));
a0_t5126.tag=0U;
a0_t5126.payload.v0.a0_m7563=a0_t5127;
return a0_t5126;
}
static a0_s4792 a0_f5129(uint32_t a0_v5130,double a0_v5131,double a0_v5132,double a0_v5133,double a0_v5134) {
uint32_t a0_t5136 = a0_v5130;
uint32_t a0_t5137 = (uint32_t)(1ULL);
bool a0_t5138 = a0_t5136<a0_t5137;
bool a0_t5142 = a0_t5138;
if (!a0_t5142) {
uint32_t a0_t5139 = a0_v5130;
uint32_t a0_t5140 = (uint32_t)(6ULL);
bool a0_t5141 = a0_t5139>a0_t5140;
a0_t5142 = a0_t5141;
}
if (a0_t5142) {
int32_t a0_t5146 = (int32_t)(401ULL);
a0_s4792 a0_t5145;__builtin_memset(&a0_t5145,0,sizeof(a0_t5145));
a0_t5145.tag=1U;
a0_t5145.payload.v1.a0_m7565=a0_t5146;
return a0_t5145;
}
a0_s2151* a0_t5153;
{
uint32_t a0_t5151 = a0_v5130;
uint32_t a0_t5152 = (uint32_t)(6ULL);
a0_s3179 a0_t5150 = a0_f3176(a0_t5151,a0_t5152);
a0_s3179 a0_v7830 = a0_t5150;
a0_s3179 a0_t7839 = a0_v7830;
uint32_t a0_t7836 = a0_t7839.tag;
uint32_t a0_t7837 = (uint32_t)(1ULL);
bool a0_t7838 = a0_t7836==a0_t7837;
if (a0_t7838) {
a0_s3179 a0_t7842 = a0_v7830;
int32_t a0_t7841 = a0_t7842.payload.v1.a0_m7589;
a0_s4792 a0_t7833;__builtin_memset(&a0_t7833,0,sizeof(a0_t7833));
a0_t7833.tag=1U;
a0_t7833.payload.v1.a0_m7565=a0_t7841;
return a0_t7833;
}
a0_s3179 a0_t7844 = a0_v7830;
a0_s2151* a0_t7843 = a0_t7844.payload.v0.a0_m7587;
a0_t5153 = a0_t7843;goto a0_yield5153;
}
a0_yield5153:;
a0_s2151* a0_v5154 = a0_t5153;
a0_s2151* a0_t5157 = a0_v5154;
double a0_t5158 = a0_v5131;
double a0_t5159 = a0_v5132;
double a0_t5160 = a0_v5133;
double a0_t5161 = a0_v5134;
a0_s4792 a0_t5156 = a0_f4786(a0_t5157,a0_t5158,a0_t5159,a0_t5160,a0_t5161);
a0_s4792 a0_v5162 = a0_t5156;
a0_s2151* a0_t5165 = a0_v5154;
a0_f3156(a0_t5165);
a0_unit a0_t5164 = {};
a0_s4792 a0_t5167 = a0_v5162;
return a0_t5167;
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
a0_t2188.payload.v1.a0_m7569=a0_t2189;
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
a0_t2210.payload.v1.a0_m7569=a0_t2211;
return a0_t2210;
}
uint64_t a0_t2216 = a0_v2197;
uint64_t a0_t2217 = a0_v2200;
uint64_t a0_t2218 = (uint64_t)((uint64_t)a0_t2216*(uint64_t)a0_t2217);
a0_s2177 a0_t2215;__builtin_memset(&a0_t2215,0,sizeof(a0_t2215));
a0_t2215.tag=0U;
a0_t2215.payload.v0.a0_m7567=a0_t2218;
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
a0_t2243.payload.v1.a0_m7573=a0_t2244;
return a0_t2243;
}
uint32_t a0_t2247 = a0_v2222;
uint32_t a0_t2248 = (uint32_t)(24ULL);
bool a0_t2249 = a0_t2247>a0_t2248;
if (a0_t2249) {
int32_t a0_t2253 = a0_c2127;
a0_s2224 a0_t2252;__builtin_memset(&a0_t2252,0,sizeof(a0_t2252));
a0_t2252.tag=1U;
a0_t2252.payload.v1.a0_m7573=a0_t2253;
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
a0_t2272.payload.v1.a0_m7573=a0_t2273;
return a0_t2272;
}
a0_s2157* a0_t2281;
{
uint64_t a0_t2278 = a0_v2263;
uint32_t a0_t2279 = a0_v2264;
uint64_t a0_t2280 = a0_v2265;
a0_s2224 a0_t2277 = a0_f2291(a0_t2278,a0_t2279,a0_t2280);
a0_s2224 a0_v7879 = a0_t2277;
a0_s2224 a0_t7888 = a0_v7879;
uint32_t a0_t7885 = a0_t7888.tag;
uint32_t a0_t7886 = (uint32_t)(1ULL);
bool a0_t7887 = a0_t7885==a0_t7886;
if (a0_t7887) {
a0_s2224 a0_t7891 = a0_v7879;
int32_t a0_t7890 = a0_t7891.payload.v1.a0_m7573;
a0_s2224 a0_t7882;__builtin_memset(&a0_t7882,0,sizeof(a0_t7882));
a0_t7882.tag=1U;
a0_t7882.payload.v1.a0_m7573=a0_t7890;
return a0_t7882;
}
a0_s2224 a0_t7893 = a0_v7879;
a0_s2157* a0_t7892 = a0_t7893.payload.v0.a0_m7571;
a0_t2281 = a0_t7892;goto a0_yield2281;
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
a0_t2288.payload.v0.a0_m7571=a0_t2289;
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
a0_t2309.payload.v1.a0_m7573=a0_t2310;
return a0_t2309;
}
uint32_t a0_t2313 = a0_v2293;
uint32_t a0_t2314 = (uint32_t)(4096ULL);
bool a0_t2315 = a0_t2313>a0_t2314;
if (a0_t2315) {
int32_t a0_t2319 = a0_c2127;
a0_s2224 a0_t2318;__builtin_memset(&a0_t2318,0,sizeof(a0_t2318));
a0_t2318.tag=1U;
a0_t2318.payload.v1.a0_m7573=a0_t2319;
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
a0_t2334.payload.v1.a0_m7573=a0_t2335;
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
a0_t2375.payload.v0.a0_m7571=a0_t2376;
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
a0_t2435.payload.v1.a0_m7577=a0_t2436;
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
a0_t2443.payload.v1.a0_m7577=a0_t2444;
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
a0_t2464.payload.v1.a0_m7577=a0_t2465;
return a0_t2464;
}
uint64_t a0_t2471;
{
uint32_t a0_t2470 = a0_v2417;
a0_s2177 a0_t2469 = a0_f2175(a0_t2470);
a0_s2177 a0_v7894 = a0_t2469;
a0_s2177 a0_t7903 = a0_v7894;
uint32_t a0_t7900 = a0_t7903.tag;
uint32_t a0_t7901 = (uint32_t)(1ULL);
bool a0_t7902 = a0_t7900==a0_t7901;
if (a0_t7902) {
a0_s2177 a0_t7906 = a0_v7894;
int32_t a0_t7905 = a0_t7906.payload.v1.a0_m7569;
a0_s2419 a0_t7897;__builtin_memset(&a0_t7897,0,sizeof(a0_t7897));
a0_t7897.tag=1U;
a0_t7897.payload.v1.a0_m7577=a0_t7905;
return a0_t7897;
}
a0_s2177 a0_t7908 = a0_v7894;
uint64_t a0_t7907 = a0_t7908.payload.v0.a0_m7567;
a0_t2471 = a0_t7907;goto a0_yield2471;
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
a0_t2482.payload.v1.a0_m7577=a0_t2483;
return a0_t2482;
}
a0_s2151* a0_t2489;
{
uint32_t a0_t2488 = a0_v2417;
a0_s3179 a0_t2487 = a0_f3211(a0_t2488);
a0_s3179 a0_v7909 = a0_t2487;
a0_s3179 a0_t7918 = a0_v7909;
uint32_t a0_t7915 = a0_t7918.tag;
uint32_t a0_t7916 = (uint32_t)(1ULL);
bool a0_t7917 = a0_t7915==a0_t7916;
if (a0_t7917) {
a0_s3179 a0_t7921 = a0_v7909;
int32_t a0_t7920 = a0_t7921.payload.v1.a0_m7589;
a0_s2419 a0_t7912;__builtin_memset(&a0_t7912,0,sizeof(a0_t7912));
a0_t7912.tag=1U;
a0_t7912.payload.v1.a0_m7577=a0_t7920;
return a0_t7912;
}
a0_s3179 a0_t7923 = a0_v7909;
a0_s2151* a0_t7922 = a0_t7923.payload.v0.a0_m7587;
a0_t2489 = a0_t7922;goto a0_yield2489;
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
a0_t2507.payload.v1.a0_m7577=a0_t2508;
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
a0_t2529.payload.v0.a0_m7575=a0_t2530;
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
a0_t2644.payload.v1.a0_m7581=a0_t2645;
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
a0_t2652.payload.v1.a0_m7581=a0_t2653;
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
a0_t2680.payload.v1.a0_m7581=a0_t2681;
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
a0_t2696.payload.v1.a0_m7581=a0_t2697;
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
a0_t2719.payload.v1.a0_m7581=a0_t2720;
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
a0_t2737.payload.v0.a0_m7579=a0_t2738;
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
a0_t2778.payload.v1.a0_m7577=a0_t2779;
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
a0_s2419 a0_v7930 = a0_t2783;
a0_s2419 a0_t7939 = a0_v7930;
uint32_t a0_t7936 = a0_t7939.tag;
uint32_t a0_t7937 = (uint32_t)(1ULL);
bool a0_t7938 = a0_t7936==a0_t7937;
if (a0_t7938) {
a0_s2419 a0_t7942 = a0_v7930;
int32_t a0_t7941 = a0_t7942.payload.v1.a0_m7577;
a0_s2419 a0_t7933;__builtin_memset(&a0_t7933,0,sizeof(a0_t7933));
a0_t7933.tag=1U;
a0_t7933.payload.v1.a0_m7577=a0_t7941;
return a0_t7933;
}
a0_s2419 a0_t7944 = a0_v7930;
a0_s2168* a0_t7943 = a0_t7944.payload.v0.a0_m7575;
a0_t2787 = a0_t7943;goto a0_yield2787;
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
uint64_t a0_t2796 = a0_t2795.a0_m7550;
double a0_t2797 = (double)(0.0);
a0_f3836(a0_t2792,a0_t2793,a0_t2796,a0_t2797);
a0_unit a0_t2790 = {};
a0_s2168* a0_t2801 = a0_v2788;
a0_s2419 a0_t2800;__builtin_memset(&a0_t2800,0,sizeof(a0_t2800));
a0_t2800.tag=0U;
a0_t2800.payload.v0.a0_m7575=a0_t2801;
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
a0_t2816.payload.v1.a0_m7585=a0_t2817;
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
a0_t2832.payload.v1.a0_m7585=a0_t2833;
return a0_t2832;
}
a0_s2146* a0_t2836 = a0_v2825;
void *a0_p2837 = (uint8_t*)a0_t2836 + 0ULL;
uint32_t a0_t2838 = a0_v2804;
__builtin_memcpy(a0_p2837,&a0_t2838,sizeof(a0_t2838));
a0_s2146* a0_t2840 = a0_v2825;
void *a0_p2841 = (uint8_t*)a0_t2840 + 8ULL;
a0_s2149 a0_t2843 = a0_f7945();
__builtin_memcpy(a0_p2841,&a0_t2843,sizeof(a0_t2843));
a0_s2146* a0_t2847 = a0_v2825;
a0_s2805 a0_t2846;__builtin_memset(&a0_t2846,0,sizeof(a0_t2846));
a0_t2846.tag=0U;
a0_t2846.payload.v0.a0_m7583=a0_t2847;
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
a0_f7957(a0_t2863);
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
uint64_t a0_t2979 = a0_t2978.a0_m7550;
a0_s2146* a0_t2980 = a0_v2953;
void *a0_p2981 = (uint8_t*)a0_t2980 + 8ULL;
a0_s2149 a0_t2981;
__builtin_memcpy(&a0_t2981,a0_p2981,sizeof(a0_t2981));
uint64_t a0_t2982 = a0_t2981.a0_m7551;
bool a0_t2983 = a0_t2979<=a0_t2982;
a0_t2984 = a0_t2983;
}
bool a0_t2993 = a0_t2984;
if (a0_t2993) {
a0_s2146* a0_t2985 = a0_v2953;
void *a0_p2986 = (uint8_t*)a0_t2985 + 8ULL;
a0_s2149 a0_t2986;
__builtin_memcpy(&a0_t2986,a0_p2986,sizeof(a0_t2986));
uint64_t a0_t2987 = a0_t2986.a0_m7551;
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
uint64_t a0_t2996 = a0_t2995.a0_m7551;
uint64_t a0_t2997 = (uint64_t)(0ULL);
bool a0_t2998 = a0_t2996==a0_t2997;
bool a0_t3006 = a0_t2998;
if (!a0_t3006) {
a0_s2146* a0_t2999 = a0_v2953;
void *a0_p3000 = (uint8_t*)a0_t2999 + 8ULL;
a0_s2149 a0_t3000;
__builtin_memcpy(&a0_t3000,a0_p3000,sizeof(a0_t3000));
a0_s2140* a0_t3001 = a0_t3000.a0_m7549;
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
bool a0_t3045 = a0_f7978(a0_t3049,a0_t3050);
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
uint64_t a0_t3070 = a0_t3069.a0_m7550;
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
a0_s2140* a0_t3079 = a0_t3078.a0_m7549;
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
a0_s2140* a0_t3108 = a0_t3107.a0_m7549;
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
uint64_t a0_t3131 = a0_t3130.a0_m7550;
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
a0_s2140* a0_t3140 = a0_t3139.a0_m7549;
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
a0_t3190.payload.v1.a0_m7589=a0_t3191;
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
a0_t3203.payload.v1.a0_m7589=a0_t3204;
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
a0_s2177 a0_v8066 = a0_t3215;
a0_s2177 a0_t8075 = a0_v8066;
uint32_t a0_t8072 = a0_t8075.tag;
uint32_t a0_t8073 = (uint32_t)(1ULL);
bool a0_t8074 = a0_t8072==a0_t8073;
if (a0_t8074) {
a0_s2177 a0_t8078 = a0_v8066;
int32_t a0_t8077 = a0_t8078.payload.v1.a0_m7569;
a0_s3179 a0_t8069;__builtin_memset(&a0_t8069,0,sizeof(a0_t8069));
a0_t8069.tag=1U;
a0_t8069.payload.v1.a0_m7589=a0_t8077;
return a0_t8069;
}
a0_s2177 a0_t8080 = a0_v8066;
uint64_t a0_t8079 = a0_t8080.payload.v0.a0_m7567;
a0_t3217 = a0_t8079;goto a0_yield3217;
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
a0_t3230.payload.v1.a0_m7589=a0_t3231;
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
a0_t3252.payload.v1.a0_m7589=a0_t3253;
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
a0_t3272.payload.v1.a0_m7589=a0_t3273;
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
a0_s685* a0_t3290 = a0_v3260;
uint64_t a0_t3291 = a0_v3239;
a0_f3297(a0_t3290,a0_t3291);
a0_unit a0_t3289 = {};
a0_s2151* a0_t3295 = a0_v3245;
a0_s3179 a0_t3294;__builtin_memset(&a0_t3294,0,sizeof(a0_t3294));
a0_t3294.tag=0U;
a0_t3294.payload.v0.a0_m7587=a0_t3295;
return a0_t3294;
}
static void a0_f3297(a0_s685* a0_v3298,uint64_t a0_v3299) {
uint64_t a0_t3301 = (uint64_t)(0ULL);
uint64_t a0_v3302 = a0_t3301;
while (true) {
uint64_t a0_t3303 = a0_v3302;
uint64_t a0_t3304 = a0_v3299;
bool a0_t3305 = a0_t3303<a0_t3304;
if (!a0_t3305) break;
{
a0_s685* a0_t3307 = a0_v3298;
uint64_t a0_t3308 = a0_v3302;
void *a0_p3309 = (uint8_t*)a0_t3307 + (intptr_t)a0_t3308 * (intptr_t)sizeof(a0_s685);
double a0_t3312 = (double)(0.0);
double a0_t3313 = (double)(0.0);
a0_s685 a0_t3311 = a0_f690(a0_t3312,a0_t3313);
__builtin_memcpy(a0_p3309,&a0_t3311,sizeof(a0_t3311));
void *a0_p3315 = (void*)&a0_v3302;
uint64_t a0_t3315;
__builtin_memcpy(&a0_t3315,a0_p3315,sizeof(a0_t3315));
uint64_t a0_t3316 = (uint64_t)(1ULL);
uint64_t a0_t3317 = (uint64_t)((uint64_t)a0_t3315+(uint64_t)a0_t3316);
__builtin_memcpy(a0_p3315,&a0_t3317,sizeof(a0_t3317));
}
}
a0_s685* a0_t3319 = a0_v3298;
int64_t a0_t3320 = (int64_t)(0ULL);
void *a0_p3321 = (uint8_t*)a0_t3319 + (intptr_t)a0_t3320 * (intptr_t)sizeof(a0_s685);
void *a0_p3322 = (uint8_t*)a0_p3321 + 0ULL;
double a0_t3323 = (double)(1.0);
__builtin_memcpy(a0_p3322,&a0_t3323,sizeof(a0_t3323));
}
static a0_a7591 a0_f3325(a0_s2140 a0_v3326) {
double a0_t3332 = (double)(1.0);
double a0_t3333 = (double)(0.0);
a0_s685 a0_t3331 = a0_f690(a0_t3332,a0_t3333);
a0_s685 a0_v3334 = a0_t3331;
double a0_t3337 = (double)(0.0);
double a0_t3338 = (double)(0.0);
a0_s685 a0_t3336 = a0_f690(a0_t3337,a0_t3338);
a0_s685 a0_v3339 = a0_t3336;
double a0_t3342 = (double)(0.0);
double a0_t3343 = (double)(0.0);
a0_s685 a0_t3341 = a0_f690(a0_t3342,a0_t3343);
a0_s685 a0_v3344 = a0_t3341;
double a0_t3347 = (double)(1.0);
double a0_t3348 = (double)(0.0);
a0_s685 a0_t3346 = a0_f690(a0_t3347,a0_t3348);
a0_s685 a0_v3349 = a0_t3346;
a0_s2140 a0_t3350 = a0_v3326;
int32_t a0_t3351 = a0_t3350.a0_m2142;
int32_t a0_t3352 = a0_c2103;
bool a0_t3353 = a0_t3351==a0_t3352;
if (a0_t3353) {
double a0_t3355 = (double)(0.7071067811865475244);
double a0_v3356 = a0_t3355;
void *a0_p3357 = (void*)&a0_v3334;
double a0_t3360 = a0_v3356;
double a0_t3361 = (double)(0.0);
a0_s685 a0_t3359 = a0_f690(a0_t3360,a0_t3361);
__builtin_memcpy(a0_p3357,&a0_t3359,sizeof(a0_t3359));
void *a0_p3363 = (void*)&a0_v3339;
a0_s685 a0_t3364 = a0_v3334;
__builtin_memcpy(a0_p3363,&a0_t3364,sizeof(a0_t3364));
void *a0_p3366 = (void*)&a0_v3344;
a0_s685 a0_t3367 = a0_v3334;
__builtin_memcpy(a0_p3366,&a0_t3367,sizeof(a0_t3367));
void *a0_p3369 = (void*)&a0_v3349;
double a0_t3372 = a0_v3356;
double a0_t3373 = -a0_t3372;
double a0_t3374 = (double)(0.0);
a0_s685 a0_t3371 = a0_f690(a0_t3373,a0_t3374);
__builtin_memcpy(a0_p3369,&a0_t3371,sizeof(a0_t3371));
}
else {
a0_s2140 a0_t3377 = a0_v3326;
int32_t a0_t3378 = a0_t3377.a0_m2142;
int32_t a0_t3379 = a0_c2105;
bool a0_t3380 = a0_t3378==a0_t3379;
bool a0_t3385 = a0_t3380;
if (!a0_t3385) {
a0_s2140 a0_t3381 = a0_v3326;
int32_t a0_t3382 = a0_t3381.a0_m2142;
int32_t a0_t3383 = a0_c2117;
bool a0_t3384 = a0_t3382==a0_t3383;
a0_t3385 = a0_t3384;
}
bool a0_t3390 = a0_t3385;
if (!a0_t3390) {
a0_s2140 a0_t3386 = a0_v3326;
int32_t a0_t3387 = a0_t3386.a0_m2142;
int32_t a0_t3388 = a0_c2121;
bool a0_t3389 = a0_t3387==a0_t3388;
a0_t3390 = a0_t3389;
}
if (a0_t3390) {
void *a0_p3392 = (void*)&a0_v3334;
double a0_t3395 = (double)(0.0);
double a0_t3396 = (double)(0.0);
a0_s685 a0_t3394 = a0_f690(a0_t3395,a0_t3396);
__builtin_memcpy(a0_p3392,&a0_t3394,sizeof(a0_t3394));
void *a0_p3398 = (void*)&a0_v3349;
a0_s685 a0_t3399 = a0_v3334;
__builtin_memcpy(a0_p3398,&a0_t3399,sizeof(a0_t3399));
void *a0_p3401 = (void*)&a0_v3339;
double a0_t3404 = (double)(1.0);
double a0_t3405 = (double)(0.0);
a0_s685 a0_t3403 = a0_f690(a0_t3404,a0_t3405);
__builtin_memcpy(a0_p3401,&a0_t3403,sizeof(a0_t3403));
void *a0_p3407 = (void*)&a0_v3344;
a0_s685 a0_t3408 = a0_v3339;
__builtin_memcpy(a0_p3407,&a0_t3408,sizeof(a0_t3408));
}
else {
a0_s2140 a0_t3411 = a0_v3326;
int32_t a0_t3412 = a0_t3411.a0_m2142;
int32_t a0_t3413 = a0_c2107;
bool a0_t3414 = a0_t3412==a0_t3413;
if (a0_t3414) {
void *a0_p3416 = (void*)&a0_v3334;
double a0_t3419 = (double)(0.0);
double a0_t3420 = (double)(0.0);
a0_s685 a0_t3418 = a0_f690(a0_t3419,a0_t3420);
__builtin_memcpy(a0_p3416,&a0_t3418,sizeof(a0_t3418));
void *a0_p3422 = (void*)&a0_v3349;
a0_s685 a0_t3423 = a0_v3334;
__builtin_memcpy(a0_p3422,&a0_t3423,sizeof(a0_t3423));
void *a0_p3425 = (void*)&a0_v3339;
double a0_t3428 = (double)(0.0);
double a0_t3429 = (double)(1.0);
double a0_t3430 = -a0_t3429;
a0_s685 a0_t3427 = a0_f690(a0_t3428,a0_t3430);
__builtin_memcpy(a0_p3425,&a0_t3427,sizeof(a0_t3427));
void *a0_p3432 = (void*)&a0_v3344;
double a0_t3435 = (double)(0.0);
double a0_t3436 = (double)(1.0);
a0_s685 a0_t3434 = a0_f690(a0_t3435,a0_t3436);
__builtin_memcpy(a0_p3432,&a0_t3434,sizeof(a0_t3434));
}
else {
a0_s2140 a0_t3439 = a0_v3326;
int32_t a0_t3440 = a0_t3439.a0_m2142;
int32_t a0_t3441 = a0_c2109;
bool a0_t3442 = a0_t3440==a0_t3441;
bool a0_t3447 = a0_t3442;
if (!a0_t3447) {
a0_s2140 a0_t3443 = a0_v3326;
int32_t a0_t3444 = a0_t3443.a0_m2142;
int32_t a0_t3445 = a0_c2119;
bool a0_t3446 = a0_t3444==a0_t3445;
a0_t3447 = a0_t3446;
}
if (a0_t3447) {
void *a0_p3449 = (void*)&a0_v3349;
double a0_t3452 = (double)(1.0);
double a0_t3453 = -a0_t3452;
double a0_t3454 = (double)(0.0);
a0_s685 a0_t3451 = a0_f690(a0_t3453,a0_t3454);
__builtin_memcpy(a0_p3449,&a0_t3451,sizeof(a0_t3451));
}
else {
{
a0_s2140 a0_t3460 = a0_v3326;
double a0_t3461 = a0_t3460.a0_m2145;
double a0_t3462 = (double)(2.0);
double a0_t3463 = a0_t3461/a0_t3462;
double a0_t3459 = cos(a0_t3463);
double a0_v3464 = a0_t3459;
a0_s2140 a0_t3467 = a0_v3326;
double a0_t3468 = a0_t3467.a0_m2145;
double a0_t3469 = (double)(2.0);
double a0_t3470 = a0_t3468/a0_t3469;
double a0_t3466 = sin(a0_t3470);
double a0_v3471 = a0_t3466;
a0_s2140 a0_t3472 = a0_v3326;
int32_t a0_t3473 = a0_t3472.a0_m2142;
int32_t a0_t3474 = a0_c2111;
bool a0_t3475 = a0_t3473==a0_t3474;
if (a0_t3475) {
void *a0_p3477 = (void*)&a0_v3334;
double a0_t3480 = a0_v3464;
double a0_t3481 = (double)(0.0);
a0_s685 a0_t3479 = a0_f690(a0_t3480,a0_t3481);
__builtin_memcpy(a0_p3477,&a0_t3479,sizeof(a0_t3479));
void *a0_p3483 = (void*)&a0_v3349;
a0_s685 a0_t3484 = a0_v3334;
__builtin_memcpy(a0_p3483,&a0_t3484,sizeof(a0_t3484));
void *a0_p3486 = (void*)&a0_v3339;
double a0_t3489 = (double)(0.0);
double a0_t3490 = a0_v3471;
double a0_t3491 = -a0_t3490;
a0_s685 a0_t3488 = a0_f690(a0_t3489,a0_t3491);
__builtin_memcpy(a0_p3486,&a0_t3488,sizeof(a0_t3488));
void *a0_p3493 = (void*)&a0_v3344;
a0_s685 a0_t3494 = a0_v3339;
__builtin_memcpy(a0_p3493,&a0_t3494,sizeof(a0_t3494));
}
else {
a0_s2140 a0_t3497 = a0_v3326;
int32_t a0_t3498 = a0_t3497.a0_m2142;
int32_t a0_t3499 = a0_c2113;
bool a0_t3500 = a0_t3498==a0_t3499;
if (a0_t3500) {
void *a0_p3502 = (void*)&a0_v3334;
double a0_t3505 = a0_v3464;
double a0_t3506 = (double)(0.0);
a0_s685 a0_t3504 = a0_f690(a0_t3505,a0_t3506);
__builtin_memcpy(a0_p3502,&a0_t3504,sizeof(a0_t3504));
void *a0_p3508 = (void*)&a0_v3349;
a0_s685 a0_t3509 = a0_v3334;
__builtin_memcpy(a0_p3508,&a0_t3509,sizeof(a0_t3509));
void *a0_p3511 = (void*)&a0_v3339;
double a0_t3514 = a0_v3471;
double a0_t3515 = -a0_t3514;
double a0_t3516 = (double)(0.0);
a0_s685 a0_t3513 = a0_f690(a0_t3515,a0_t3516);
__builtin_memcpy(a0_p3511,&a0_t3513,sizeof(a0_t3513));
void *a0_p3518 = (void*)&a0_v3344;
double a0_t3521 = a0_v3471;
double a0_t3522 = (double)(0.0);
a0_s685 a0_t3520 = a0_f690(a0_t3521,a0_t3522);
__builtin_memcpy(a0_p3518,&a0_t3520,sizeof(a0_t3520));
}
else {
{
void *a0_p3526 = (void*)&a0_v3334;
double a0_t3529 = a0_v3464;
double a0_t3530 = a0_v3471;
double a0_t3531 = -a0_t3530;
a0_s685 a0_t3528 = a0_f690(a0_t3529,a0_t3531);
__builtin_memcpy(a0_p3526,&a0_t3528,sizeof(a0_t3528));
void *a0_p3533 = (void*)&a0_v3349;
double a0_t3536 = a0_v3464;
double a0_t3537 = a0_v3471;
a0_s685 a0_t3535 = a0_f690(a0_t3536,a0_t3537);
__builtin_memcpy(a0_p3533,&a0_t3535,sizeof(a0_t3535));
}
}
}
}
}
}
}
}
a0_s685 a0_t3540 = a0_v3334;
a0_s685 a0_t3541 = a0_v3339;
a0_s685 a0_t3542 = a0_v3344;
a0_s685 a0_t3543 = a0_v3349;
a0_a7591 a0_t3539;
a0_t3539.data[0]=a0_t3540;
a0_t3539.data[1]=a0_t3541;
a0_t3539.data[2]=a0_t3542;
a0_t3539.data[3]=a0_t3543;
return a0_t3539;
}
static void a0_f3545(a0_s2151* a0_v3546,a0_s2140 a0_v3547,uint64_t a0_v3548,uint64_t a0_v3549) {
uint64_t a0_t3551 = (uint64_t)(1ULL);
uint64_t a0_t3552 = (uint64_t)a0_t3551;
a0_s2140 a0_t3553 = a0_v3547;
uint32_t a0_t3554 = a0_t3553.a0_m2143;
uint64_t a0_t3555 = (uint64_t)a0_t3554;
uint64_t a0_t3556 = (uint64_t)((uint64_t)a0_t3552<<((uint64_t)a0_t3555 & 63));
uint64_t a0_v3557 = a0_t3556;
uint64_t a0_t3558 = (uint64_t)(0ULL);
uint64_t a0_v3559 = a0_t3558;
a0_s2140 a0_t3560 = a0_v3547;
int32_t a0_t3561 = a0_t3560.a0_m2142;
int32_t a0_t3562 = a0_c2117;
bool a0_t3563 = a0_t3561>=a0_t3562;
if (a0_t3563) {
void *a0_p3565 = (void*)&a0_v3559;
uint64_t a0_t3566 = (uint64_t)(1ULL);
uint64_t a0_t3567 = (uint64_t)a0_t3566;
a0_s2140 a0_t3568 = a0_v3547;
uint32_t a0_t3569 = a0_t3568.a0_m2144;
uint64_t a0_t3570 = (uint64_t)a0_t3569;
uint64_t a0_t3571 = (uint64_t)((uint64_t)a0_t3567<<((uint64_t)a0_t3570 & 63));
__builtin_memcpy(a0_p3565,&a0_t3571,sizeof(a0_t3571));
}
uint64_t a0_t3574 = a0_v3548;
uint64_t a0_t3575 = a0_v3557;
uint64_t a0_t3576 = a0_t3574|a0_t3575;
uint64_t a0_t3577 = a0_v3559;
uint64_t a0_t3578 = a0_t3576|a0_t3577;
uint64_t a0_v3579 = a0_t3578;
uint64_t a0_t3580 = (uint64_t)(18446744073709551615ULL);
uint64_t a0_t3581 = a0_v3579;
uint64_t a0_t3582 = a0_t3580^a0_t3581;
uint64_t a0_v3583 = a0_t3582;
uint64_t a0_t3584 = a0_v3549;
uint64_t a0_t3585 = a0_v3559;
uint64_t a0_t3586 = a0_t3584|a0_t3585;
uint64_t a0_v3587 = a0_t3586;
uint64_t a0_t3588;
a0_s2140 a0_t3589 = a0_v3547;
int32_t a0_t3590 = a0_t3589.a0_m2142;
int32_t a0_t3591 = a0_c2121;
bool a0_t3592 = a0_t3590==a0_t3591;
if (a0_t3592) {
uint64_t a0_t3594 = a0_v3557;
uint64_t a0_t3595 = a0_v3559;
uint64_t a0_t3596 = a0_t3594|a0_t3595;
a0_t3588 = a0_t3596;goto a0_yield3588;
}
else {
{
uint64_t a0_t3600 = a0_v3557;
a0_t3588 = a0_t3600;goto a0_yield3588;
}
}
a0_yield3588:;
uint64_t a0_v3602 = a0_t3588;
a0_s2140 a0_t3603 = a0_v3547;
int32_t a0_t3604 = a0_t3603.a0_m2142;
int32_t a0_t3605 = a0_c2105;
bool a0_t3606 = a0_t3604==a0_t3605;
bool a0_t3611 = a0_t3606;
if (!a0_t3611) {
a0_s2140 a0_t3607 = a0_v3547;
int32_t a0_t3608 = a0_t3607.a0_m2142;
int32_t a0_t3609 = a0_c2117;
bool a0_t3610 = a0_t3608==a0_t3609;
a0_t3611 = a0_t3610;
}
bool a0_t3616 = a0_t3611;
if (!a0_t3616) {
a0_s2140 a0_t3612 = a0_v3547;
int32_t a0_t3613 = a0_t3612.a0_m2142;
int32_t a0_t3614 = a0_c2121;
bool a0_t3615 = a0_t3613==a0_t3614;
a0_t3616 = a0_t3615;
}
bool a0_v3617 = a0_t3616;
a0_s2140 a0_t3622 = a0_v3547;
a0_a7591 a0_t3621 = a0_f3325(a0_t3622);
a0_a7591 a0_v3623 = a0_t3621;
a0_s2151* a0_t3624 = a0_v3546;
void *a0_p3625 = (uint8_t*)a0_t3624 + 16ULL;
a0_s685* a0_t3625;
__builtin_memcpy(&a0_t3625,a0_p3625,sizeof(a0_t3625));
a0_s685* a0_v3626 = a0_t3625;
a0_s2151* a0_t3627 = a0_v3546;
void *a0_p3628 = (uint8_t*)a0_t3627 + 8ULL;
uint64_t a0_t3628;
__builtin_memcpy(&a0_t3628,a0_p3628,sizeof(a0_t3628));
uint64_t a0_v3629 = a0_t3628;
uint64_t a0_t3630 = a0_v3583;
uint64_t a0_t3631 = a0_v3579;
uint64_t a0_t3632 = (uint64_t)(1ULL);
uint64_t a0_t3633 = (uint64_t)((uint64_t)a0_t3631+(uint64_t)a0_t3632);
uint64_t a0_t3634 = a0_t3630&a0_t3633;
uint64_t a0_v3635 = a0_t3634;
uint64_t a0_t3636 = a0_v3579;
uint64_t a0_t3637 = a0_v3579;
uint64_t a0_t3638 = (uint64_t)(1ULL);
uint64_t a0_t3639 = (uint64_t)((uint64_t)a0_t3637+(uint64_t)a0_t3638);
uint64_t a0_t3640 = a0_t3636&a0_t3639;
uint64_t a0_t3641 = a0_v3629;
uint64_t a0_t3642 = a0_t3640|a0_t3641;
uint64_t a0_v3643 = a0_t3642;
uint64_t a0_t3644 = a0_v3643;
uint64_t a0_t3645 = a0_v3643;
uint64_t a0_t3646 = ~a0_t3645;
uint64_t a0_t3647 = (uint64_t)(1ULL);
uint64_t a0_t3648 = (uint64_t)((uint64_t)a0_t3646+(uint64_t)a0_t3647);
uint64_t a0_t3649 = a0_t3644&a0_t3648;
uint64_t a0_v3650 = a0_t3649;
uint64_t a0_t3651 = a0_v3587;
uint64_t a0_v3652 = a0_t3651;
while (true) {
uint64_t a0_t3655 = a0_v3652;
uint64_t a0_t3656 = a0_v3602;
uint64_t a0_t3657 = a0_t3655^a0_t3656;
uint64_t a0_v3658 = a0_t3657;
uint64_t a0_t3659 = (uint64_t)(0ULL);
uint64_t a0_v3660 = a0_t3659;
while (true) {
uint64_t a0_t3663 = a0_v3652;
uint64_t a0_t3664 = a0_v3660;
uint64_t a0_t3665 = (uint64_t)((uint64_t)a0_t3663+(uint64_t)a0_t3664);
uint64_t a0_v3666 = a0_t3665;
uint64_t a0_t3667 = a0_v3658;
uint64_t a0_t3668 = a0_v3660;
uint64_t a0_t3669 = (uint64_t)((uint64_t)a0_t3667+(uint64_t)a0_t3668);
uint64_t a0_v3670 = a0_t3669;
a0_s685* a0_t3671 = a0_v3626;
uint64_t a0_t3672 = a0_v3666;
void *a0_p3673 = (uint8_t*)a0_t3671 + (intptr_t)a0_t3672 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3673;
__builtin_memcpy(&a0_t3673,a0_p3673,sizeof(a0_t3673));
a0_s685 a0_v3674 = a0_t3673;
a0_s685* a0_t3675 = a0_v3626;
uint64_t a0_t3676 = a0_v3670;
void *a0_p3677 = (uint8_t*)a0_t3675 + (intptr_t)a0_t3676 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3677;
__builtin_memcpy(&a0_t3677,a0_p3677,sizeof(a0_t3677));
a0_s685 a0_v3678 = a0_t3677;
bool a0_t3679 = a0_v3617;
if (a0_t3679) {
a0_s685* a0_t3681 = a0_v3626;
uint64_t a0_t3682 = a0_v3666;
void *a0_p3683 = (uint8_t*)a0_t3681 + (intptr_t)a0_t3682 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3684 = a0_v3678;
__builtin_memcpy(a0_p3683,&a0_t3684,sizeof(a0_t3684));
a0_s685* a0_t3686 = a0_v3626;
uint64_t a0_t3687 = a0_v3670;
void *a0_p3688 = (uint8_t*)a0_t3686 + (intptr_t)a0_t3687 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3689 = a0_v3674;
__builtin_memcpy(a0_p3688,&a0_t3689,sizeof(a0_t3689));
}
else {
a0_s2140 a0_t3692 = a0_v3547;
int32_t a0_t3693 = a0_t3692.a0_m2142;
int32_t a0_t3694 = a0_c2115;
bool a0_t3695 = a0_t3693==a0_t3694;
bool a0_t3700 = a0_t3695;
if (!a0_t3700) {
a0_s2140 a0_t3696 = a0_v3547;
int32_t a0_t3697 = a0_t3696.a0_m2142;
int32_t a0_t3698 = a0_c2109;
bool a0_t3699 = a0_t3697==a0_t3698;
a0_t3700 = a0_t3699;
}
bool a0_t3705 = a0_t3700;
if (!a0_t3705) {
a0_s2140 a0_t3701 = a0_v3547;
int32_t a0_t3702 = a0_t3701.a0_m2142;
int32_t a0_t3703 = a0_c2119;
bool a0_t3704 = a0_t3702==a0_t3703;
a0_t3705 = a0_t3704;
}
if (a0_t3705) {
a0_s685* a0_t3707 = a0_v3626;
uint64_t a0_t3708 = a0_v3666;
void *a0_p3709 = (uint8_t*)a0_t3707 + (intptr_t)a0_t3708 * (intptr_t)sizeof(a0_s685);
void *a0_p3712 = (void*)&a0_v3623;
int64_t a0_t3713 = (int64_t)(0ULL);
if((uint64_t)a0_t3713>=4ULL)__builtin_trap();
void *a0_p3714 = (uint8_t*)a0_p3712 + (intptr_t)a0_t3713 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3714;
__builtin_memcpy(&a0_t3714,a0_p3714,sizeof(a0_t3714));
a0_s685 a0_t3715 = a0_v3674;
a0_s685 a0_t3711 = a0_f700(a0_t3714,a0_t3715);
__builtin_memcpy(a0_p3709,&a0_t3711,sizeof(a0_t3711));
a0_s685* a0_t3717 = a0_v3626;
uint64_t a0_t3718 = a0_v3670;
void *a0_p3719 = (uint8_t*)a0_t3717 + (intptr_t)a0_t3718 * (intptr_t)sizeof(a0_s685);
void *a0_p3722 = (void*)&a0_v3623;
int64_t a0_t3723 = (int64_t)(3ULL);
if((uint64_t)a0_t3723>=4ULL)__builtin_trap();
void *a0_p3724 = (uint8_t*)a0_p3722 + (intptr_t)a0_t3723 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3724;
__builtin_memcpy(&a0_t3724,a0_p3724,sizeof(a0_t3724));
a0_s685 a0_t3725 = a0_v3678;
a0_s685 a0_t3721 = a0_f700(a0_t3724,a0_t3725);
__builtin_memcpy(a0_p3719,&a0_t3721,sizeof(a0_t3721));
}
else {
a0_s2140 a0_t3728 = a0_v3547;
int32_t a0_t3729 = a0_t3728.a0_m2142;
int32_t a0_t3730 = a0_c2113;
bool a0_t3731 = a0_t3729==a0_t3730;
bool a0_t3736 = a0_t3731;
if (!a0_t3736) {
a0_s2140 a0_t3732 = a0_v3547;
int32_t a0_t3733 = a0_t3732.a0_m2142;
int32_t a0_t3734 = a0_c2103;
bool a0_t3735 = a0_t3733==a0_t3734;
a0_t3736 = a0_t3735;
}
if (a0_t3736) {
a0_s685* a0_t3738 = a0_v3626;
uint64_t a0_t3739 = a0_v3666;
void *a0_p3740 = (uint8_t*)a0_t3738 + (intptr_t)a0_t3739 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3745 = a0_v3674;
void *a0_p3746 = (void*)&a0_v3623;
int64_t a0_t3747 = (int64_t)(0ULL);
if((uint64_t)a0_t3747>=4ULL)__builtin_trap();
void *a0_p3748 = (uint8_t*)a0_p3746 + (intptr_t)a0_t3747 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3748;
__builtin_memcpy(&a0_t3748,a0_p3748,sizeof(a0_t3748));
double a0_t3749 = a0_t3748.a0_m688;
a0_s685 a0_t3744 = a0_f757(a0_t3745,a0_t3749);
a0_s685 a0_t3752 = a0_v3678;
void *a0_p3753 = (void*)&a0_v3623;
int64_t a0_t3754 = (int64_t)(1ULL);
if((uint64_t)a0_t3754>=4ULL)__builtin_trap();
void *a0_p3755 = (uint8_t*)a0_p3753 + (intptr_t)a0_t3754 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3755;
__builtin_memcpy(&a0_t3755,a0_p3755,sizeof(a0_t3755));
double a0_t3756 = a0_t3755.a0_m688;
a0_s685 a0_t3751 = a0_f757(a0_t3752,a0_t3756);
a0_s685 a0_t3742 = a0_f729(a0_t3744,a0_t3751);
__builtin_memcpy(a0_p3740,&a0_t3742,sizeof(a0_t3742));
a0_s685* a0_t3758 = a0_v3626;
uint64_t a0_t3759 = a0_v3670;
void *a0_p3760 = (uint8_t*)a0_t3758 + (intptr_t)a0_t3759 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3765 = a0_v3674;
void *a0_p3766 = (void*)&a0_v3623;
int64_t a0_t3767 = (int64_t)(2ULL);
if((uint64_t)a0_t3767>=4ULL)__builtin_trap();
void *a0_p3768 = (uint8_t*)a0_p3766 + (intptr_t)a0_t3767 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3768;
__builtin_memcpy(&a0_t3768,a0_p3768,sizeof(a0_t3768));
double a0_t3769 = a0_t3768.a0_m688;
a0_s685 a0_t3764 = a0_f757(a0_t3765,a0_t3769);
a0_s685 a0_t3772 = a0_v3678;
void *a0_p3773 = (void*)&a0_v3623;
int64_t a0_t3774 = (int64_t)(3ULL);
if((uint64_t)a0_t3774>=4ULL)__builtin_trap();
void *a0_p3775 = (uint8_t*)a0_p3773 + (intptr_t)a0_t3774 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3775;
__builtin_memcpy(&a0_t3775,a0_p3775,sizeof(a0_t3775));
double a0_t3776 = a0_t3775.a0_m688;
a0_s685 a0_t3771 = a0_f757(a0_t3772,a0_t3776);
a0_s685 a0_t3762 = a0_f729(a0_t3764,a0_t3771);
__builtin_memcpy(a0_p3760,&a0_t3762,sizeof(a0_t3762));
}
else {
{
a0_s685* a0_t3780 = a0_v3626;
uint64_t a0_t3781 = a0_v3666;
void *a0_p3782 = (uint8_t*)a0_t3780 + (intptr_t)a0_t3781 * (intptr_t)sizeof(a0_s685);
void *a0_p3785 = (void*)&a0_v3623;
int64_t a0_t3786 = (int64_t)(0ULL);
if((uint64_t)a0_t3786>=4ULL)__builtin_trap();
void *a0_p3787 = (uint8_t*)a0_p3785 + (intptr_t)a0_t3786 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3787;
__builtin_memcpy(&a0_t3787,a0_p3787,sizeof(a0_t3787));
a0_s685 a0_t3788 = a0_v3674;
void *a0_p3789 = (void*)&a0_v3623;
int64_t a0_t3790 = (int64_t)(1ULL);
if((uint64_t)a0_t3790>=4ULL)__builtin_trap();
void *a0_p3791 = (uint8_t*)a0_p3789 + (intptr_t)a0_t3790 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3791;
__builtin_memcpy(&a0_t3791,a0_p3791,sizeof(a0_t3791));
a0_s685 a0_t3792 = a0_v3678;
a0_s685 a0_t3784 = a0_f849(a0_t3787,a0_t3788,a0_t3791,a0_t3792);
__builtin_memcpy(a0_p3782,&a0_t3784,sizeof(a0_t3784));
a0_s685* a0_t3794 = a0_v3626;
uint64_t a0_t3795 = a0_v3670;
void *a0_p3796 = (uint8_t*)a0_t3794 + (intptr_t)a0_t3795 * (intptr_t)sizeof(a0_s685);
void *a0_p3799 = (void*)&a0_v3623;
int64_t a0_t3800 = (int64_t)(2ULL);
if((uint64_t)a0_t3800>=4ULL)__builtin_trap();
void *a0_p3801 = (uint8_t*)a0_p3799 + (intptr_t)a0_t3800 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3801;
__builtin_memcpy(&a0_t3801,a0_p3801,sizeof(a0_t3801));
a0_s685 a0_t3802 = a0_v3674;
void *a0_p3803 = (void*)&a0_v3623;
int64_t a0_t3804 = (int64_t)(3ULL);
if((uint64_t)a0_t3804>=4ULL)__builtin_trap();
void *a0_p3805 = (uint8_t*)a0_p3803 + (intptr_t)a0_t3804 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t3805;
__builtin_memcpy(&a0_t3805,a0_p3805,sizeof(a0_t3805));
a0_s685 a0_t3806 = a0_v3678;
a0_s685 a0_t3798 = a0_f849(a0_t3801,a0_t3802,a0_t3805,a0_t3806);
__builtin_memcpy(a0_p3796,&a0_t3798,sizeof(a0_t3798));
}
}
}
}
void *a0_p3808 = (void*)&a0_v3660;
uint64_t a0_t3808;
__builtin_memcpy(&a0_t3808,a0_p3808,sizeof(a0_t3808));
uint64_t a0_t3809 = a0_v3635;
uint64_t a0_t3810 = (uint64_t)((uint64_t)a0_t3808+(uint64_t)a0_t3809);
__builtin_memcpy(a0_p3808,&a0_t3810,sizeof(a0_t3810));
uint64_t a0_t3811 = a0_v3660;
uint64_t a0_t3812 = a0_v3650;
bool a0_t3813 = a0_t3811>=a0_t3812;
if (a0_t3813) {
break;
}
}
void *a0_p3818 = (void*)&a0_v3652;
uint64_t a0_t3819 = a0_v3652;
uint64_t a0_t3820 = a0_v3579;
uint64_t a0_t3821 = a0_t3819|a0_t3820;
uint64_t a0_t3822 = a0_v3650;
uint64_t a0_t3823 = (uint64_t)((uint64_t)a0_t3821+(uint64_t)a0_t3822);
uint64_t a0_t3824 = a0_v3583;
uint64_t a0_t3825 = a0_t3823&a0_t3824;
uint64_t a0_t3826 = a0_v3587;
uint64_t a0_t3827 = a0_t3825|a0_t3826;
__builtin_memcpy(a0_p3818,&a0_t3827,sizeof(a0_t3827));
uint64_t a0_t3829 = a0_v3652;
uint64_t a0_t3830 = a0_v3629;
bool a0_t3831 = a0_t3829>=a0_t3830;
if (a0_t3831) {
break;
}
}
}
static void a0_f3836(a0_s2151* a0_v3837,a0_s2146* a0_v3838,uint64_t a0_v3839,double a0_v3840) {
a0_s2151* a0_t3842 = a0_v3837;
void *a0_p3843 = (uint8_t*)a0_t3842 + 8ULL;
uint64_t a0_t3843;
__builtin_memcpy(&a0_t3843,a0_p3843,sizeof(a0_t3843));
uint64_t a0_t3844 = (uint64_t)(1ULL);
uint64_t a0_t3845 = (uint64_t)((uint64_t)a0_t3843-(uint64_t)a0_t3844);
uint64_t a0_v3846 = a0_t3845;
uint64_t a0_t3847 = (uint64_t)(0ULL);
uint64_t a0_v3848 = a0_t3847;
while (true) {
uint64_t a0_t3849 = a0_v3848;
a0_s2146* a0_t3850 = a0_v3838;
void *a0_p3851 = (uint8_t*)a0_t3850 + 8ULL;
a0_s2149 a0_t3851;
__builtin_memcpy(&a0_t3851,a0_p3851,sizeof(a0_t3851));
uint64_t a0_t3852 = a0_t3851.a0_m7550;
bool a0_t3853 = a0_t3849<a0_t3852;
if (!a0_t3853) break;
{
a0_s2146* a0_t3855 = a0_v3838;
void *a0_p3856 = (uint8_t*)a0_t3855 + 8ULL;
a0_s2149 a0_t3856;
__builtin_memcpy(&a0_t3856,a0_p3856,sizeof(a0_t3856));
a0_s2140* a0_t3857 = a0_t3856.a0_m7549;
uint64_t a0_t3858 = a0_v3848;
void *a0_p3859 = (uint8_t*)a0_t3857 + (intptr_t)a0_t3858 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t3859;
__builtin_memcpy(&a0_t3859,a0_p3859,sizeof(a0_t3859));
a0_s2140 a0_v3860 = a0_t3859;
uint64_t a0_t3861 = (uint64_t)(1ULL);
uint64_t a0_t3862 = (uint64_t)a0_t3861;
a0_s2140 a0_t3863 = a0_v3860;
uint32_t a0_t3864 = a0_t3863.a0_m2143;
uint64_t a0_t3865 = (uint64_t)a0_t3864;
uint64_t a0_t3866 = (uint64_t)((uint64_t)a0_t3862<<((uint64_t)a0_t3865 & 63));
uint64_t a0_v3867 = a0_t3866;
a0_s2140 a0_t3868 = a0_v3860;
int32_t a0_t3869 = a0_t3868.a0_m2142;
int32_t a0_t3870 = a0_c2117;
bool a0_t3871 = a0_t3869>=a0_t3870;
if (a0_t3871) {
void *a0_p3873 = (void*)&a0_v3867;
uint64_t a0_t3874 = a0_v3867;
uint64_t a0_t3875 = (uint64_t)(1ULL);
uint64_t a0_t3876 = (uint64_t)a0_t3875;
a0_s2140 a0_t3877 = a0_v3860;
uint32_t a0_t3878 = a0_t3877.a0_m2144;
uint64_t a0_t3879 = (uint64_t)a0_t3878;
uint64_t a0_t3880 = (uint64_t)((uint64_t)a0_t3876<<((uint64_t)a0_t3879 & 63));
uint64_t a0_t3881 = a0_t3874|a0_t3880;
__builtin_memcpy(a0_p3873,&a0_t3881,sizeof(a0_t3881));
}
void *a0_p3884 = (void*)&a0_v3846;
uint64_t a0_t3885 = a0_v3846;
uint64_t a0_t3886 = a0_v3846;
uint64_t a0_t3887 = a0_v3867;
uint64_t a0_t3888 = a0_t3886&a0_t3887;
uint64_t a0_t3889 = a0_t3885^a0_t3888;
__builtin_memcpy(a0_p3884,&a0_t3889,sizeof(a0_t3889));
a0_s2151* a0_t3893 = a0_v3837;
a0_s2140 a0_t3894 = a0_v3860;
uint64_t a0_t3895 = a0_v3846;
uint64_t a0_t3896 = (uint64_t)(0ULL);
a0_f3545(a0_t3893,a0_t3894,a0_t3895,a0_t3896);
a0_unit a0_t3892 = {};
uint64_t a0_t3898 = a0_v3848;
uint64_t a0_t3899 = a0_v3839;
bool a0_t3900 = a0_t3898==a0_t3899;
if (a0_t3900) {
void *a0_p3902 = (void*)&a0_v3860;
void *a0_p3903 = (uint8_t*)a0_p3902 + 16ULL;
double a0_t3904 = a0_v3840;
__builtin_memcpy(a0_p3903,&a0_t3904,sizeof(a0_t3904));
a0_s2151* a0_t3908 = a0_v3837;
a0_s2140 a0_t3909 = a0_v3860;
uint64_t a0_t3910 = a0_v3846;
uint64_t a0_t3911 = (uint64_t)(0ULL);
a0_f3545(a0_t3908,a0_t3909,a0_t3910,a0_t3911);
a0_unit a0_t3907 = {};
}
void *a0_p3914 = (void*)&a0_v3848;
uint64_t a0_t3914;
__builtin_memcpy(&a0_t3914,a0_p3914,sizeof(a0_t3914));
uint64_t a0_t3915 = (uint64_t)(1ULL);
uint64_t a0_t3916 = (uint64_t)((uint64_t)a0_t3914+(uint64_t)a0_t3915);
__builtin_memcpy(a0_p3914,&a0_t3916,sizeof(a0_t3916));
}
}
}
static bool a0_f3918(a0_s2151* a0_v3919) {
a0_s2151* a0_t3921 = a0_v3919;
uint64_t a0_t3922 = (uint64_t)(0ULL);
a0_s2151* a0_t3923 = (a0_s2151*)(uintptr_t)a0_t3922;
bool a0_t3924 = a0_t3921==a0_t3923;
bool a0_t3930 = a0_t3924;
if (!a0_t3930) {
a0_s2151* a0_t3925 = a0_v3919;
void *a0_p3926 = (uint8_t*)a0_t3925 + 16ULL;
a0_s685* a0_t3926;
__builtin_memcpy(&a0_t3926,a0_p3926,sizeof(a0_t3926));
uint64_t a0_t3927 = (uint64_t)(0ULL);
a0_s685* a0_t3928 = (a0_s685*)(uintptr_t)a0_t3927;
bool a0_t3929 = a0_t3926==a0_t3928;
a0_t3930 = a0_t3929;
}
bool a0_t3935 = a0_t3930;
if (!a0_t3935) {
a0_s2151* a0_t3931 = a0_v3919;
void *a0_p3932 = (uint8_t*)a0_t3931 + 0ULL;
uint32_t a0_t3932;
__builtin_memcpy(&a0_t3932,a0_p3932,sizeof(a0_t3932));
uint32_t a0_t3933 = (uint32_t)(0ULL);
bool a0_t3934 = a0_t3932==a0_t3933;
a0_t3935 = a0_t3934;
}
bool a0_t3940 = a0_t3935;
if (!a0_t3940) {
a0_s2151* a0_t3936 = a0_v3919;
void *a0_p3937 = (uint8_t*)a0_t3936 + 0ULL;
uint32_t a0_t3937;
__builtin_memcpy(&a0_t3937,a0_p3937,sizeof(a0_t3937));
uint32_t a0_t3938 = (uint32_t)(62ULL);
bool a0_t3939 = a0_t3937>a0_t3938;
a0_t3940 = a0_t3939;
}
if (a0_t3940) {
bool a0_t3942 = false;
return a0_t3942;
}
int64_t a0_t3945 = (int64_t)(1ULL);
int64_t a0_t3946 = (int64_t)(0ULL-(uint64_t)a0_t3945);
int64_t a0_t3947 = (int64_t)a0_t3946;
uint64_t a0_t3948 = (uint64_t)a0_t3947;
uint64_t a0_t3949 = (uint64_t)(1ULL);
uint64_t a0_t3950 = a0_t3948 >> ((uint64_t)a0_t3949 & 63);
uint64_t a0_t3951 = (uint64_t)a0_t3950;
uint64_t a0_v3952 = a0_t3951;
a0_s2151* a0_t3953 = a0_v3919;
void *a0_p3954 = (uint8_t*)a0_t3953 + 8ULL;
uint64_t a0_t3954;
__builtin_memcpy(&a0_t3954,a0_p3954,sizeof(a0_t3954));
uint64_t a0_t3955 = (uint64_t)(1ULL);
uint64_t a0_t3956 = (uint64_t)a0_t3955;
a0_s2151* a0_t3957 = a0_v3919;
void *a0_p3958 = (uint8_t*)a0_t3957 + 0ULL;
uint32_t a0_t3958;
__builtin_memcpy(&a0_t3958,a0_p3958,sizeof(a0_t3958));
uint64_t a0_t3959 = (uint64_t)a0_t3958;
uint64_t a0_t3960 = (uint64_t)((uint64_t)a0_t3956<<((uint64_t)a0_t3959 & 63));
bool a0_t3961 = a0_t3954==a0_t3960;
bool a0_t3969 = a0_t3961;
if (a0_t3969) {
a0_s2151* a0_t3962 = a0_v3919;
void *a0_p3963 = (uint8_t*)a0_t3962 + 8ULL;
uint64_t a0_t3963;
__builtin_memcpy(&a0_t3963,a0_p3963,sizeof(a0_t3963));
uint64_t a0_t3964 = a0_v3952;
uint64_t a0_t3965 = (uint64_t)sizeof(a0_s685);
uint64_t a0_t3966 = (uint64_t)a0_t3965;
uint64_t a0_t3967 = (uint64_t)a0_udiv(a0_t3964,a0_t3966,64,0);
bool a0_t3968 = a0_t3963<=a0_t3967;
a0_t3969 = a0_t3968;
}
return a0_t3969;
}
static int32_t a0_f3971(a0_s2151* a0_v3972,a0_s2140 a0_v3973) {
a0_s2151* a0_t3977 = a0_v3972;
bool a0_t3976 = a0_f3918(a0_t3977);
bool a0_t3978 = !a0_t3976;
bool a0_t3985 = a0_t3978;
if (!a0_t3985) {
a0_s2151* a0_t3981 = a0_v3972;
void *a0_p3982 = (uint8_t*)a0_t3981 + 0ULL;
uint32_t a0_t3982;
__builtin_memcpy(&a0_t3982,a0_p3982,sizeof(a0_t3982));
a0_s2140 a0_t3983 = a0_v3973;
bool a0_t3980 = a0_f2894(a0_t3982,a0_t3983);
bool a0_t3984 = !a0_t3980;
a0_t3985 = a0_t3984;
}
if (a0_t3985) {
int32_t a0_t3987 = a0_c2123;
return a0_t3987;
}
a0_s2151* a0_t3992 = a0_v3972;
a0_s2140 a0_t3993 = a0_v3973;
uint64_t a0_t3994 = (uint64_t)(0ULL);
uint64_t a0_t3995 = (uint64_t)(0ULL);
a0_f3545(a0_t3992,a0_t3993,a0_t3994,a0_t3995);
a0_unit a0_t3991 = {};
int32_t a0_t3997 = (int32_t)(0ULL);
return a0_t3997;
}
static int32_t a0_f3999(a0_s2151* a0_v4000,a0_s2140 a0_v4001,uint64_t a0_v4002,uint64_t a0_v4003) {
a0_s2151* a0_t4007 = a0_v4000;
bool a0_t4006 = a0_f3918(a0_t4007);
bool a0_t4008 = !a0_t4006;
bool a0_t4015 = a0_t4008;
if (!a0_t4015) {
a0_s2151* a0_t4011 = a0_v4000;
void *a0_p4012 = (uint8_t*)a0_t4011 + 0ULL;
uint32_t a0_t4012;
__builtin_memcpy(&a0_t4012,a0_p4012,sizeof(a0_t4012));
a0_s2140 a0_t4013 = a0_v4001;
bool a0_t4010 = a0_f2894(a0_t4012,a0_t4013);
bool a0_t4014 = !a0_t4010;
a0_t4015 = a0_t4014;
}
bool a0_t4020 = a0_t4015;
if (!a0_t4020) {
uint64_t a0_t4016 = a0_v4002;
a0_s2151* a0_t4017 = a0_v4000;
void *a0_p4018 = (uint8_t*)a0_t4017 + 8ULL;
uint64_t a0_t4018;
__builtin_memcpy(&a0_t4018,a0_p4018,sizeof(a0_t4018));
bool a0_t4019 = a0_t4016>=a0_t4018;
a0_t4020 = a0_t4019;
}
bool a0_t4026 = a0_t4020;
if (!a0_t4026) {
uint64_t a0_t4021 = a0_v4003;
uint64_t a0_t4022 = a0_v4002;
uint64_t a0_t4023 = a0_t4021&a0_t4022;
uint64_t a0_t4024 = a0_v4003;
bool a0_t4025 = a0_t4023!=a0_t4024;
a0_t4026 = a0_t4025;
}
bool a0_t4037 = a0_t4026;
if (!a0_t4037) {
uint64_t a0_t4027 = a0_v4002;
uint64_t a0_t4028 = (uint64_t)(1ULL);
uint64_t a0_t4029 = (uint64_t)a0_t4028;
a0_s2140 a0_t4030 = a0_v4001;
uint32_t a0_t4031 = a0_t4030.a0_m2143;
uint64_t a0_t4032 = (uint64_t)a0_t4031;
uint64_t a0_t4033 = (uint64_t)((uint64_t)a0_t4029<<((uint64_t)a0_t4032 & 63));
uint64_t a0_t4034 = a0_t4027&a0_t4033;
uint64_t a0_t4035 = (uint64_t)(0ULL);
bool a0_t4036 = a0_t4034!=a0_t4035;
a0_t4037 = a0_t4036;
}
bool a0_t4053 = a0_t4037;
if (!a0_t4053) {
a0_s2140 a0_t4038 = a0_v4001;
int32_t a0_t4039 = a0_t4038.a0_m2142;
int32_t a0_t4040 = a0_c2117;
bool a0_t4041 = a0_t4039>=a0_t4040;
bool a0_t4052 = a0_t4041;
if (a0_t4052) {
uint64_t a0_t4042 = a0_v4002;
uint64_t a0_t4043 = (uint64_t)(1ULL);
uint64_t a0_t4044 = (uint64_t)a0_t4043;
a0_s2140 a0_t4045 = a0_v4001;
uint32_t a0_t4046 = a0_t4045.a0_m2144;
uint64_t a0_t4047 = (uint64_t)a0_t4046;
uint64_t a0_t4048 = (uint64_t)((uint64_t)a0_t4044<<((uint64_t)a0_t4047 & 63));
uint64_t a0_t4049 = a0_t4042&a0_t4048;
uint64_t a0_t4050 = (uint64_t)(0ULL);
bool a0_t4051 = a0_t4049!=a0_t4050;
a0_t4052 = a0_t4051;
}
a0_t4053 = a0_t4052;
}
if (a0_t4053) {
int32_t a0_t4055 = a0_c2123;
return a0_t4055;
}
a0_s2151* a0_t4060 = a0_v4000;
a0_s2140 a0_t4061 = a0_v4001;
uint64_t a0_t4062 = a0_v4002;
uint64_t a0_t4063 = a0_v4003;
a0_f3545(a0_t4060,a0_t4061,a0_t4062,a0_t4063);
a0_unit a0_t4059 = {};
int32_t a0_t4065 = (int32_t)(0ULL);
return a0_t4065;
}
static a0_s3179 a0_f4067(a0_s2146* a0_v4068,uint32_t a0_v4069) {
a0_s2146* a0_t4073 = a0_v4068;
bool a0_t4072 = a0_f3115(a0_t4073);
bool a0_t4074 = !a0_t4072;
if (a0_t4074) {
int32_t a0_t4078 = a0_c2123;
a0_s3179 a0_t4077;__builtin_memset(&a0_t4077,0,sizeof(a0_t4077));
a0_t4077.tag=1U;
a0_t4077.payload.v1.a0_m7589=a0_t4078;
return a0_t4077;
}
a0_s2151* a0_t4086;
{
a0_s2146* a0_t4083 = a0_v4068;
void *a0_p4084 = (uint8_t*)a0_t4083 + 0ULL;
uint32_t a0_t4084;
__builtin_memcpy(&a0_t4084,a0_p4084,sizeof(a0_t4084));
uint32_t a0_t4085 = a0_v4069;
a0_s3179 a0_t4082 = a0_f3176(a0_t4084,a0_t4085);
a0_s3179 a0_v8084 = a0_t4082;
a0_s3179 a0_t8093 = a0_v8084;
uint32_t a0_t8090 = a0_t8093.tag;
uint32_t a0_t8091 = (uint32_t)(1ULL);
bool a0_t8092 = a0_t8090==a0_t8091;
if (a0_t8092) {
a0_s3179 a0_t8096 = a0_v8084;
int32_t a0_t8095 = a0_t8096.payload.v1.a0_m7589;
a0_s3179 a0_t8087;__builtin_memset(&a0_t8087,0,sizeof(a0_t8087));
a0_t8087.tag=1U;
a0_t8087.payload.v1.a0_m7589=a0_t8095;
return a0_t8087;
}
a0_s3179 a0_t8098 = a0_v8084;
a0_s2151* a0_t8097 = a0_t8098.payload.v0.a0_m7587;
a0_t4086 = a0_t8097;goto a0_yield4086;
}
a0_yield4086:;
a0_s2151* a0_v4087 = a0_t4086;
a0_s2151* a0_t4090 = a0_v4087;
a0_s2146* a0_t4091 = a0_v4068;
a0_s2146* a0_t4092 = a0_v4068;
void *a0_p4093 = (uint8_t*)a0_t4092 + 8ULL;
a0_s2149 a0_t4093;
__builtin_memcpy(&a0_t4093,a0_p4093,sizeof(a0_t4093));
uint64_t a0_t4094 = a0_t4093.a0_m7550;
double a0_t4095 = (double)(0.0);
a0_f3836(a0_t4090,a0_t4091,a0_t4094,a0_t4095);
a0_unit a0_t4089 = {};
a0_s2151* a0_t4099 = a0_v4087;
a0_s3179 a0_t4098;__builtin_memset(&a0_t4098,0,sizeof(a0_t4098));
a0_t4098.tag=0U;
a0_t4098.payload.v0.a0_m7587=a0_t4099;
return a0_t4098;
}
static a0_s4104 a0_f4101(a0_s2151* a0_v4102,uint64_t a0_v4103) {
a0_s2151* a0_t4108 = a0_v4102;
bool a0_t4107 = a0_f3918(a0_t4108);
bool a0_t4109 = !a0_t4107;
bool a0_t4114 = a0_t4109;
if (!a0_t4114) {
uint64_t a0_t4110 = a0_v4103;
a0_s2151* a0_t4111 = a0_v4102;
void *a0_p4112 = (uint8_t*)a0_t4111 + 8ULL;
uint64_t a0_t4112;
__builtin_memcpy(&a0_t4112,a0_p4112,sizeof(a0_t4112));
bool a0_t4113 = a0_t4110>=a0_t4112;
a0_t4114 = a0_t4113;
}
if (a0_t4114) {
int32_t a0_t4118 = a0_c2123;
a0_s4104 a0_t4117;__builtin_memset(&a0_t4117,0,sizeof(a0_t4117));
a0_t4117.tag=1U;
a0_t4117.payload.v1.a0_m7595=a0_t4118;
return a0_t4117;
}
a0_s2151* a0_t4121 = a0_v4102;
void *a0_p4122 = (uint8_t*)a0_t4121 + 16ULL;
a0_s685* a0_t4122;
__builtin_memcpy(&a0_t4122,a0_p4122,sizeof(a0_t4122));
uint64_t a0_t4123 = a0_v4103;
void *a0_p4124 = (uint8_t*)a0_t4122 + (intptr_t)a0_t4123 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4124;
__builtin_memcpy(&a0_t4124,a0_p4124,sizeof(a0_t4124));
a0_s685 a0_v4125 = a0_t4124;
a0_s685 a0_t4128 = a0_v4125;
double a0_t4129 = a0_t4128.a0_m688;
a0_s685 a0_t4130 = a0_v4125;
double a0_t4131 = a0_t4130.a0_m688;
double a0_t4132 = a0_t4129*a0_t4131;
a0_s685 a0_t4133 = a0_v4125;
double a0_t4134 = a0_t4133.a0_m689;
a0_s685 a0_t4135 = a0_v4125;
double a0_t4136 = a0_t4135.a0_m689;
double a0_t4137 = a0_t4134*a0_t4136;
double a0_t4138 = a0_t4132+a0_t4137;
a0_s4104 a0_t4127;__builtin_memset(&a0_t4127,0,sizeof(a0_t4127));
a0_t4127.tag=0U;
a0_t4127.payload.v0.a0_m7593=a0_t4138;
return a0_t4127;
}
static a0_s1938 a0_f4140(a0_s2151* a0_v4141,uint32_t* a0_v4142,uint32_t a0_v4143,double* a0_v4144,uint64_t a0_v4145) {
a0_s2151* a0_t4149 = a0_v4141;
bool a0_t4148 = a0_f3918(a0_t4149);
bool a0_t4150 = !a0_t4148;
if (a0_t4150) {
int32_t a0_t4154 = a0_c2123;
a0_s1938 a0_t4153;__builtin_memset(&a0_t4153,0,sizeof(a0_t4153));
a0_t4153.tag=1U;
a0_t4153.payload.v1.a0_m7561=a0_t4154;
return a0_t4153;
}
a0_s892 a0_t4165;
{
a0_s2151* a0_t4159 = a0_v4141;
void *a0_p4160 = (uint8_t*)a0_t4159 + 0ULL;
uint32_t a0_t4160;
__builtin_memcpy(&a0_t4160,a0_p4160,sizeof(a0_t4160));
uint32_t* a0_t4161 = a0_v4142;
uint32_t a0_t4162 = a0_v4143;
double* a0_t4163 = a0_v4144;
uint64_t a0_t4164 = a0_v4145;
a0_s907 a0_t4158 = a0_f898(a0_t4160,a0_t4161,a0_t4162,a0_t4163,a0_t4164);
a0_s907 a0_v8099 = a0_t4158;
a0_s907 a0_t8108 = a0_v8099;
uint32_t a0_t8105 = a0_t8108.tag;
uint32_t a0_t8106 = (uint32_t)(1ULL);
bool a0_t8107 = a0_t8105==a0_t8106;
if (a0_t8107) {
a0_s907 a0_t8111 = a0_v8099;
int32_t a0_t8110 = a0_t8111.payload.v1.a0_m7599;
a0_s1938 a0_t8102;__builtin_memset(&a0_t8102,0,sizeof(a0_t8102));
a0_t8102.tag=1U;
a0_t8102.payload.v1.a0_m7561=a0_t8110;
return a0_t8102;
}
a0_s907 a0_t8113 = a0_v8099;
a0_s892 a0_t8112 = a0_t8113.payload.v0.a0_m7597;
a0_t4165 = a0_t8112;goto a0_yield4165;
}
a0_yield4165:;
a0_s892 a0_v4166 = a0_t4165;
uint64_t a0_t4167 = (uint64_t)(0ULL);
uint64_t a0_v4168 = a0_t4167;
uint32_t a0_t4169 = a0_v4143;
uint32_t a0_t4170 = (uint32_t)(1ULL);
bool a0_t4171 = a0_t4169==a0_t4170;
if (a0_t4171) {
void *a0_p4173 = (void*)&a0_v4166;
void *a0_p4174 = (uint8_t*)a0_p4173 + 0ULL;
int64_t a0_t4175 = (int64_t)(0ULL);
if((uint64_t)a0_t4175>=63ULL)__builtin_trap();
void *a0_p4176 = (uint8_t*)a0_p4174 + (intptr_t)a0_t4175 * (intptr_t)sizeof(uint64_t);
uint64_t a0_t4176;
__builtin_memcpy(&a0_t4176,a0_p4176,sizeof(a0_t4176));
uint64_t a0_v4177 = a0_t4176;
double a0_t4178 = (double)(0.0);
double a0_v4179 = a0_t4178;
double a0_t4180 = (double)(0.0);
double a0_v4181 = a0_t4180;
uint64_t a0_t4182 = (uint64_t)(0ULL);
uint64_t a0_v4183 = a0_t4182;
while (true) {
uint64_t a0_t4184 = a0_v4183;
a0_s2151* a0_t4185 = a0_v4141;
void *a0_p4186 = (uint8_t*)a0_t4185 + 8ULL;
uint64_t a0_t4186;
__builtin_memcpy(&a0_t4186,a0_p4186,sizeof(a0_t4186));
uint64_t a0_t4187 = (uint64_t)(2ULL);
uint64_t a0_t4188 = (uint64_t)a0_udiv(a0_t4186,a0_t4187,64,0);
bool a0_t4189 = a0_t4184<a0_t4188;
if (!a0_t4189) break;
{
uint64_t a0_t4191 = a0_v4183;
uint64_t a0_t4192 = a0_v4183;
uint64_t a0_t4193 = (uint64_t)(18446744073709551615ULL);
uint64_t a0_t4194 = a0_v4177;
uint64_t a0_t4195 = (uint64_t)(1ULL);
uint64_t a0_t4196 = (uint64_t)((uint64_t)a0_t4194-(uint64_t)a0_t4195);
uint64_t a0_t4197 = a0_t4193^a0_t4196;
uint64_t a0_t4198 = a0_t4192&a0_t4197;
uint64_t a0_t4199 = (uint64_t)((uint64_t)a0_t4191+(uint64_t)a0_t4198);
uint64_t a0_v4200 = a0_t4199;
void *a0_p4201 = (void*)&a0_v4179;
double a0_t4201;
__builtin_memcpy(&a0_t4201,a0_p4201,sizeof(a0_t4201));
a0_s2151* a0_t4204 = a0_v4141;
void *a0_p4205 = (uint8_t*)a0_t4204 + 16ULL;
a0_s685* a0_t4205;
__builtin_memcpy(&a0_t4205,a0_p4205,sizeof(a0_t4205));
uint64_t a0_t4206 = a0_v4200;
void *a0_p4207 = (uint8_t*)a0_t4205 + (intptr_t)a0_t4206 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4207;
__builtin_memcpy(&a0_t4207,a0_p4207,sizeof(a0_t4207));
double a0_t4203 = a0_f789(a0_t4207);
double a0_t4208 = a0_t4201+a0_t4203;
__builtin_memcpy(a0_p4201,&a0_t4208,sizeof(a0_t4208));
void *a0_p4209 = (void*)&a0_v4181;
double a0_t4209;
__builtin_memcpy(&a0_t4209,a0_p4209,sizeof(a0_t4209));
a0_s2151* a0_t4212 = a0_v4141;
void *a0_p4213 = (uint8_t*)a0_t4212 + 16ULL;
a0_s685* a0_t4213;
__builtin_memcpy(&a0_t4213,a0_p4213,sizeof(a0_t4213));
uint64_t a0_t4214 = a0_v4200;
uint64_t a0_t4215 = a0_v4177;
uint64_t a0_t4216 = a0_t4214|a0_t4215;
void *a0_p4217 = (uint8_t*)a0_t4213 + (intptr_t)a0_t4216 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4217;
__builtin_memcpy(&a0_t4217,a0_p4217,sizeof(a0_t4217));
double a0_t4211 = a0_f789(a0_t4217);
double a0_t4218 = a0_t4209+a0_t4211;
__builtin_memcpy(a0_p4209,&a0_t4218,sizeof(a0_t4218));
void *a0_p4219 = (void*)&a0_v4183;
uint64_t a0_t4219;
__builtin_memcpy(&a0_t4219,a0_p4219,sizeof(a0_t4219));
uint64_t a0_t4220 = (uint64_t)(1ULL);
uint64_t a0_t4221 = (uint64_t)((uint64_t)a0_t4219+(uint64_t)a0_t4220);
__builtin_memcpy(a0_p4219,&a0_t4221,sizeof(a0_t4221));
}
}
double* a0_t4223 = a0_v4144;
int64_t a0_t4224 = (int64_t)(0ULL);
void *a0_p4225 = (uint8_t*)a0_t4223 + (intptr_t)a0_t4224 * (intptr_t)sizeof(double);
double a0_t4226 = a0_v4179;
__builtin_memcpy(a0_p4225,&a0_t4226,sizeof(a0_t4226));
double* a0_t4228 = a0_v4144;
int64_t a0_t4229 = (int64_t)(1ULL);
void *a0_p4230 = (uint8_t*)a0_t4228 + (intptr_t)a0_t4229 * (intptr_t)sizeof(double);
double a0_t4231 = a0_v4181;
__builtin_memcpy(a0_p4230,&a0_t4231,sizeof(a0_t4231));
a0_unit a0_t4235 = {};
a0_s1938 a0_t4234;__builtin_memset(&a0_t4234,0,sizeof(a0_t4234));
a0_t4234.tag=0U;
a0_t4234.payload.v0.a0_m7559=a0_t4235;
return a0_t4234;
}
while (true) {
uint64_t a0_t4238 = a0_v4168;
a0_s2151* a0_t4239 = a0_v4141;
void *a0_p4240 = (uint8_t*)a0_t4239 + 8ULL;
uint64_t a0_t4240;
__builtin_memcpy(&a0_t4240,a0_p4240,sizeof(a0_t4240));
bool a0_t4241 = a0_t4238<a0_t4240;
if (!a0_t4241) break;
{
a0_s2151* a0_t4243 = a0_v4141;
void *a0_p4244 = (uint8_t*)a0_t4243 + 16ULL;
a0_s685* a0_t4244;
__builtin_memcpy(&a0_t4244,a0_p4244,sizeof(a0_t4244));
uint64_t a0_t4245 = a0_v4168;
void *a0_p4246 = (uint8_t*)a0_t4244 + (intptr_t)a0_t4245 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4246;
__builtin_memcpy(&a0_t4246,a0_p4246,sizeof(a0_t4246));
a0_s685 a0_v4247 = a0_t4246;
void *a0_p4250 = (void*)&a0_v4166;
a0_s892* a0_t4251 = a0_p4250;
a0_s892* a0_t4252 = (a0_s892*)a0_t4251;
uint64_t a0_t4253 = a0_v4168;
a0_s685 a0_t4254 = a0_v4247;
double a0_t4255 = a0_t4254.a0_m688;
a0_s685 a0_t4256 = a0_v4247;
double a0_t4257 = a0_t4256.a0_m689;
double* a0_t4258 = a0_v4144;
a0_f1035(a0_t4252,a0_t4253,a0_t4255,a0_t4257,a0_t4258);
a0_unit a0_t4249 = {};
void *a0_p4260 = (void*)&a0_v4168;
uint64_t a0_t4260;
__builtin_memcpy(&a0_t4260,a0_p4260,sizeof(a0_t4260));
uint64_t a0_t4261 = (uint64_t)(1ULL);
uint64_t a0_t4262 = (uint64_t)((uint64_t)a0_t4260+(uint64_t)a0_t4261);
__builtin_memcpy(a0_p4260,&a0_t4262,sizeof(a0_t4262));
}
}
a0_unit a0_t4266 = {};
a0_s1938 a0_t4265;__builtin_memset(&a0_t4265,0,sizeof(a0_t4265));
a0_t4265.tag=0U;
a0_t4265.payload.v0.a0_m7559=a0_t4266;
return a0_t4265;
}
static a0_s4104 a0_f4268(a0_s2151* a0_v4269,uint32_t a0_v4270,int32_t a0_v4271) {
a0_s2151* a0_t4275 = a0_v4269;
bool a0_t4274 = a0_f3918(a0_t4275);
bool a0_t4276 = !a0_t4274;
bool a0_t4281 = a0_t4276;
if (!a0_t4281) {
uint32_t a0_t4277 = a0_v4270;
a0_s2151* a0_t4278 = a0_v4269;
void *a0_p4279 = (uint8_t*)a0_t4278 + 0ULL;
uint32_t a0_t4279;
__builtin_memcpy(&a0_t4279,a0_p4279,sizeof(a0_t4279));
bool a0_t4280 = a0_t4277>=a0_t4279;
a0_t4281 = a0_t4280;
}
bool a0_t4285 = a0_t4281;
if (!a0_t4285) {
int32_t a0_t4282 = a0_v4271;
int32_t a0_t4283 = (int32_t)(0ULL);
bool a0_t4284 = a0_t4282<a0_t4283;
a0_t4285 = a0_t4284;
}
bool a0_t4289 = a0_t4285;
if (!a0_t4289) {
int32_t a0_t4286 = a0_v4271;
int32_t a0_t4287 = (int32_t)(2ULL);
bool a0_t4288 = a0_t4286>a0_t4287;
a0_t4289 = a0_t4288;
}
if (a0_t4289) {
int32_t a0_t4293 = a0_c2123;
a0_s4104 a0_t4292;__builtin_memset(&a0_t4292,0,sizeof(a0_t4292));
a0_t4292.tag=1U;
a0_t4292.payload.v1.a0_m7595=a0_t4293;
return a0_t4292;
}
uint64_t a0_t4296 = (uint64_t)(1ULL);
uint64_t a0_t4297 = (uint64_t)a0_t4296;
uint32_t a0_t4298 = a0_v4270;
uint64_t a0_t4299 = (uint64_t)a0_t4298;
uint64_t a0_t4300 = (uint64_t)((uint64_t)a0_t4297<<((uint64_t)a0_t4299 & 63));
uint64_t a0_v4301 = a0_t4300;
double a0_t4302 = (double)(0.0);
double a0_v4303 = a0_t4302;
uint64_t a0_t4304 = (uint64_t)(0ULL);
uint64_t a0_v4305 = a0_t4304;
a0_s2151* a0_t4306 = a0_v4269;
void *a0_p4307 = (uint8_t*)a0_t4306 + 16ULL;
a0_s685* a0_t4307;
__builtin_memcpy(&a0_t4307,a0_p4307,sizeof(a0_t4307));
a0_s685* a0_v4308 = a0_t4307;
uint64_t a0_t4309 = (uint64_t)(18446744073709551615ULL);
uint64_t a0_t4310 = a0_v4301;
uint64_t a0_t4311 = (uint64_t)(1ULL);
uint64_t a0_t4312 = (uint64_t)((uint64_t)a0_t4310-(uint64_t)a0_t4311);
uint64_t a0_t4313 = a0_t4309^a0_t4312;
uint64_t a0_v4314 = a0_t4313;
a0_s2151* a0_t4315 = a0_v4269;
void *a0_p4316 = (uint8_t*)a0_t4315 + 8ULL;
uint64_t a0_t4316;
__builtin_memcpy(&a0_t4316,a0_p4316,sizeof(a0_t4316));
uint64_t a0_t4317 = (uint64_t)(2ULL);
uint64_t a0_t4318 = (uint64_t)a0_udiv(a0_t4316,a0_t4317,64,0);
uint64_t a0_v4319 = a0_t4318;
int32_t a0_t4320 = a0_v4271;
int32_t a0_t4321 = (int32_t)(0ULL);
bool a0_t4322 = a0_t4320==a0_t4321;
if (a0_t4322) {
while (true) {
uint64_t a0_t4324 = a0_v4305;
uint64_t a0_t4325 = a0_v4319;
bool a0_t4326 = a0_t4324<a0_t4325;
if (!a0_t4326) break;
{
uint64_t a0_t4328 = a0_v4305;
uint64_t a0_t4329 = a0_v4305;
uint64_t a0_t4330 = a0_v4314;
uint64_t a0_t4331 = a0_t4329&a0_t4330;
uint64_t a0_t4332 = (uint64_t)((uint64_t)a0_t4328+(uint64_t)a0_t4331);
uint64_t a0_v4333 = a0_t4332;
a0_s685* a0_t4334 = a0_v4308;
uint64_t a0_t4335 = a0_v4333;
void *a0_p4336 = (uint8_t*)a0_t4334 + (intptr_t)a0_t4335 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4336;
__builtin_memcpy(&a0_t4336,a0_p4336,sizeof(a0_t4336));
a0_s685 a0_v4337 = a0_t4336;
a0_s685* a0_t4338 = a0_v4308;
uint64_t a0_t4339 = a0_v4333;
uint64_t a0_t4340 = a0_v4301;
uint64_t a0_t4341 = a0_t4339|a0_t4340;
void *a0_p4342 = (uint8_t*)a0_t4338 + (intptr_t)a0_t4341 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4342;
__builtin_memcpy(&a0_t4342,a0_p4342,sizeof(a0_t4342));
a0_s685 a0_v4343 = a0_t4342;
void *a0_p4344 = (void*)&a0_v4303;
double a0_t4345 = a0_v4303;
a0_s685 a0_t4346 = a0_v4337;
double a0_t4347 = a0_t4346.a0_m688;
a0_s685 a0_t4348 = a0_v4337;
double a0_t4349 = a0_t4348.a0_m688;
double a0_t4350 = a0_t4347*a0_t4349;
double a0_t4351 = a0_t4345+a0_t4350;
a0_s685 a0_t4352 = a0_v4337;
double a0_t4353 = a0_t4352.a0_m689;
a0_s685 a0_t4354 = a0_v4337;
double a0_t4355 = a0_t4354.a0_m689;
double a0_t4356 = a0_t4353*a0_t4355;
double a0_t4357 = a0_t4351+a0_t4356;
a0_s685 a0_t4358 = a0_v4343;
double a0_t4359 = a0_t4358.a0_m688;
a0_s685 a0_t4360 = a0_v4343;
double a0_t4361 = a0_t4360.a0_m688;
double a0_t4362 = a0_t4359*a0_t4361;
double a0_t4363 = a0_t4357-a0_t4362;
a0_s685 a0_t4364 = a0_v4343;
double a0_t4365 = a0_t4364.a0_m689;
a0_s685 a0_t4366 = a0_v4343;
double a0_t4367 = a0_t4366.a0_m689;
double a0_t4368 = a0_t4365*a0_t4367;
double a0_t4369 = a0_t4363-a0_t4368;
__builtin_memcpy(a0_p4344,&a0_t4369,sizeof(a0_t4369));
void *a0_p4371 = (void*)&a0_v4305;
uint64_t a0_t4371;
__builtin_memcpy(&a0_t4371,a0_p4371,sizeof(a0_t4371));
uint64_t a0_t4372 = (uint64_t)(1ULL);
uint64_t a0_t4373 = (uint64_t)((uint64_t)a0_t4371+(uint64_t)a0_t4372);
__builtin_memcpy(a0_p4371,&a0_t4373,sizeof(a0_t4373));
}
}
}
else {
int32_t a0_t4376 = a0_v4271;
int32_t a0_t4377 = (int32_t)(1ULL);
bool a0_t4378 = a0_t4376==a0_t4377;
if (a0_t4378) {
while (true) {
uint64_t a0_t4380 = a0_v4305;
uint64_t a0_t4381 = a0_v4319;
bool a0_t4382 = a0_t4380<a0_t4381;
if (!a0_t4382) break;
{
uint64_t a0_t4384 = a0_v4305;
uint64_t a0_t4385 = a0_v4305;
uint64_t a0_t4386 = a0_v4314;
uint64_t a0_t4387 = a0_t4385&a0_t4386;
uint64_t a0_t4388 = (uint64_t)((uint64_t)a0_t4384+(uint64_t)a0_t4387);
uint64_t a0_v4389 = a0_t4388;
a0_s685* a0_t4390 = a0_v4308;
uint64_t a0_t4391 = a0_v4389;
void *a0_p4392 = (uint8_t*)a0_t4390 + (intptr_t)a0_t4391 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4392;
__builtin_memcpy(&a0_t4392,a0_p4392,sizeof(a0_t4392));
a0_s685 a0_v4393 = a0_t4392;
a0_s685* a0_t4394 = a0_v4308;
uint64_t a0_t4395 = a0_v4389;
uint64_t a0_t4396 = a0_v4301;
uint64_t a0_t4397 = a0_t4395|a0_t4396;
void *a0_p4398 = (uint8_t*)a0_t4394 + (intptr_t)a0_t4397 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4398;
__builtin_memcpy(&a0_t4398,a0_p4398,sizeof(a0_t4398));
a0_s685 a0_v4399 = a0_t4398;
void *a0_p4400 = (void*)&a0_v4303;
double a0_t4401 = a0_v4303;
double a0_t4402 = (double)(2.0);
a0_s685 a0_t4403 = a0_v4393;
double a0_t4404 = a0_t4403.a0_m688;
a0_s685 a0_t4405 = a0_v4399;
double a0_t4406 = a0_t4405.a0_m688;
double a0_t4407 = a0_t4404*a0_t4406;
a0_s685 a0_t4408 = a0_v4393;
double a0_t4409 = a0_t4408.a0_m689;
a0_s685 a0_t4410 = a0_v4399;
double a0_t4411 = a0_t4410.a0_m689;
double a0_t4412 = a0_t4409*a0_t4411;
double a0_t4413 = a0_t4407+a0_t4412;
double a0_t4414 = a0_t4402*a0_t4413;
double a0_t4415 = a0_t4401+a0_t4414;
__builtin_memcpy(a0_p4400,&a0_t4415,sizeof(a0_t4415));
void *a0_p4417 = (void*)&a0_v4305;
uint64_t a0_t4417;
__builtin_memcpy(&a0_t4417,a0_p4417,sizeof(a0_t4417));
uint64_t a0_t4418 = (uint64_t)(1ULL);
uint64_t a0_t4419 = (uint64_t)((uint64_t)a0_t4417+(uint64_t)a0_t4418);
__builtin_memcpy(a0_p4417,&a0_t4419,sizeof(a0_t4419));
}
}
}
else {
{
while (true) {
uint64_t a0_t4423 = a0_v4305;
uint64_t a0_t4424 = a0_v4319;
bool a0_t4425 = a0_t4423<a0_t4424;
if (!a0_t4425) break;
{
uint64_t a0_t4427 = a0_v4305;
uint64_t a0_t4428 = a0_v4305;
uint64_t a0_t4429 = a0_v4314;
uint64_t a0_t4430 = a0_t4428&a0_t4429;
uint64_t a0_t4431 = (uint64_t)((uint64_t)a0_t4427+(uint64_t)a0_t4430);
uint64_t a0_v4432 = a0_t4431;
a0_s685* a0_t4433 = a0_v4308;
uint64_t a0_t4434 = a0_v4432;
void *a0_p4435 = (uint8_t*)a0_t4433 + (intptr_t)a0_t4434 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4435;
__builtin_memcpy(&a0_t4435,a0_p4435,sizeof(a0_t4435));
a0_s685 a0_v4436 = a0_t4435;
a0_s685* a0_t4437 = a0_v4308;
uint64_t a0_t4438 = a0_v4432;
uint64_t a0_t4439 = a0_v4301;
uint64_t a0_t4440 = a0_t4438|a0_t4439;
void *a0_p4441 = (uint8_t*)a0_t4437 + (intptr_t)a0_t4440 * (intptr_t)sizeof(a0_s685);
a0_s685 a0_t4441;
__builtin_memcpy(&a0_t4441,a0_p4441,sizeof(a0_t4441));
a0_s685 a0_v4442 = a0_t4441;
void *a0_p4443 = (void*)&a0_v4303;
double a0_t4444 = a0_v4303;
double a0_t4445 = (double)(2.0);
a0_s685 a0_t4446 = a0_v4436;
double a0_t4447 = a0_t4446.a0_m688;
a0_s685 a0_t4448 = a0_v4442;
double a0_t4449 = a0_t4448.a0_m689;
double a0_t4450 = a0_t4447*a0_t4449;
a0_s685 a0_t4451 = a0_v4436;
double a0_t4452 = a0_t4451.a0_m689;
a0_s685 a0_t4453 = a0_v4442;
double a0_t4454 = a0_t4453.a0_m688;
double a0_t4455 = a0_t4452*a0_t4454;
double a0_t4456 = a0_t4450-a0_t4455;
double a0_t4457 = a0_t4445*a0_t4456;
double a0_t4458 = a0_t4444+a0_t4457;
__builtin_memcpy(a0_p4443,&a0_t4458,sizeof(a0_t4458));
void *a0_p4460 = (void*)&a0_v4305;
uint64_t a0_t4460;
__builtin_memcpy(&a0_t4460,a0_p4460,sizeof(a0_t4460));
uint64_t a0_t4461 = (uint64_t)(1ULL);
uint64_t a0_t4462 = (uint64_t)((uint64_t)a0_t4460+(uint64_t)a0_t4461);
__builtin_memcpy(a0_p4460,&a0_t4462,sizeof(a0_t4462));
}
}
}
}
}
double a0_t4466 = a0_v4303;
a0_s4104 a0_t4465;__builtin_memset(&a0_t4465,0,sizeof(a0_t4465));
a0_t4465.tag=0U;
a0_t4465.payload.v0.a0_m7593=a0_t4466;
return a0_t4465;
}
static a0_s4104 a0_f4468(a0_s2146* a0_v4469,uint64_t a0_v4470,uint32_t a0_v4471,int32_t a0_v4472,uint32_t a0_v4473) {
a0_s2146* a0_t4477 = a0_v4469;
bool a0_t4476 = a0_f3115(a0_t4477);
bool a0_t4478 = !a0_t4476;
bool a0_t4484 = a0_t4478;
if (!a0_t4484) {
uint64_t a0_t4479 = a0_v4470;
a0_s2146* a0_t4480 = a0_v4469;
void *a0_p4481 = (uint8_t*)a0_t4480 + 8ULL;
a0_s2149 a0_t4481;
__builtin_memcpy(&a0_t4481,a0_p4481,sizeof(a0_t4481));
uint64_t a0_t4482 = a0_t4481.a0_m7550;
bool a0_t4483 = a0_t4479>=a0_t4482;
a0_t4484 = a0_t4483;
}
bool a0_t4489 = a0_t4484;
if (!a0_t4489) {
uint32_t a0_t4485 = a0_v4471;
a0_s2146* a0_t4486 = a0_v4469;
void *a0_p4487 = (uint8_t*)a0_t4486 + 0ULL;
uint32_t a0_t4487;
__builtin_memcpy(&a0_t4487,a0_p4487,sizeof(a0_t4487));
bool a0_t4488 = a0_t4485>=a0_t4487;
a0_t4489 = a0_t4488;
}
bool a0_t4493 = a0_t4489;
if (!a0_t4493) {
int32_t a0_t4490 = a0_v4472;
int32_t a0_t4491 = (int32_t)(0ULL);
bool a0_t4492 = a0_t4490<a0_t4491;
a0_t4493 = a0_t4492;
}
bool a0_t4497 = a0_t4493;
if (!a0_t4497) {
int32_t a0_t4494 = a0_v4472;
int32_t a0_t4495 = (int32_t)(2ULL);
bool a0_t4496 = a0_t4494>a0_t4495;
a0_t4497 = a0_t4496;
}
if (a0_t4497) {
int32_t a0_t4501 = a0_c2123;
a0_s4104 a0_t4500;__builtin_memset(&a0_t4500,0,sizeof(a0_t4500));
a0_t4500.tag=1U;
a0_t4500.payload.v1.a0_m7595=a0_t4501;
return a0_t4500;
}
a0_s2146* a0_t4504 = a0_v4469;
void *a0_p4505 = (uint8_t*)a0_t4504 + 8ULL;
a0_s2149 a0_t4505;
__builtin_memcpy(&a0_t4505,a0_p4505,sizeof(a0_t4505));
a0_s2140* a0_t4506 = a0_t4505.a0_m7549;
uint64_t a0_t4507 = a0_v4470;
void *a0_p4508 = (uint8_t*)a0_t4506 + (intptr_t)a0_t4507 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t4508;
__builtin_memcpy(&a0_t4508,a0_p4508,sizeof(a0_t4508));
a0_s2140 a0_v4509 = a0_t4508;
a0_s2140 a0_t4512 = a0_v4509;
int32_t a0_t4513 = a0_t4512.a0_m2142;
bool a0_t4511 = a0_f2871(a0_t4513);
bool a0_t4514 = !a0_t4511;
if (a0_t4514) {
int32_t a0_t4518 = a0_c2123;
a0_s4104 a0_t4517;__builtin_memset(&a0_t4517,0,sizeof(a0_t4517));
a0_t4517.tag=1U;
a0_t4517.payload.v1.a0_m7595=a0_t4518;
return a0_t4517;
}
double a0_t4521 = (double)(1.5707963267948966192);
double a0_v4522 = a0_t4521;
a0_s2151* a0_t4528;
{
a0_s2146* a0_t4525 = a0_v4469;
void *a0_p4526 = (uint8_t*)a0_t4525 + 0ULL;
uint32_t a0_t4526;
__builtin_memcpy(&a0_t4526,a0_p4526,sizeof(a0_t4526));
uint32_t a0_t4527 = a0_v4473;
a0_s3179 a0_t4524 = a0_f3176(a0_t4526,a0_t4527);
a0_s3179 a0_v8122 = a0_t4524;
a0_s3179 a0_t8131 = a0_v8122;
uint32_t a0_t8128 = a0_t8131.tag;
uint32_t a0_t8129 = (uint32_t)(1ULL);
bool a0_t8130 = a0_t8128==a0_t8129;
if (a0_t8130) {
a0_s3179 a0_t8134 = a0_v8122;
int32_t a0_t8133 = a0_t8134.payload.v1.a0_m7589;
a0_s4104 a0_t8125;__builtin_memset(&a0_t8125,0,sizeof(a0_t8125));
a0_t8125.tag=1U;
a0_t8125.payload.v1.a0_m7595=a0_t8133;
return a0_t8125;
}
a0_s3179 a0_t8136 = a0_v8122;
a0_s2151* a0_t8135 = a0_t8136.payload.v0.a0_m7587;
a0_t4528 = a0_t8135;goto a0_yield4528;
}
a0_yield4528:;
a0_s2151* a0_v4529 = a0_t4528;
a0_s2151* a0_t4532 = a0_v4529;
a0_s2146* a0_t4533 = a0_v4469;
uint64_t a0_t4534 = a0_v4470;
double a0_t4535 = a0_v4522;
a0_f3836(a0_t4532,a0_t4533,a0_t4534,a0_t4535);
a0_unit a0_t4531 = {};
a0_s2151* a0_t4539 = a0_v4529;
uint32_t a0_t4540 = a0_v4471;
int32_t a0_t4541 = a0_v4472;
a0_s4104 a0_t4538 = a0_f4268(a0_t4539,a0_t4540,a0_t4541);
a0_s4104 a0_v4542 = a0_t4538;
a0_s2151* a0_t4545 = a0_v4529;
void *a0_p4546 = (uint8_t*)a0_t4545 + 16ULL;
a0_s685* a0_t4546;
__builtin_memcpy(&a0_t4546,a0_p4546,sizeof(a0_t4546));
a0_s2151* a0_t4547 = a0_v4529;
void *a0_p4548 = (uint8_t*)a0_t4547 + 8ULL;
uint64_t a0_t4548;
__builtin_memcpy(&a0_t4548,a0_p4548,sizeof(a0_t4548));
a0_f3297(a0_t4546,a0_t4548);
a0_unit a0_t4544 = {};
a0_s2151* a0_t4552 = a0_v4529;
a0_s2146* a0_t4553 = a0_v4469;
uint64_t a0_t4554 = a0_v4470;
double a0_t4555 = a0_v4522;
double a0_t4556 = -a0_t4555;
a0_f3836(a0_t4552,a0_t4553,a0_t4554,a0_t4556);
a0_unit a0_t4551 = {};
a0_s2151* a0_t4560 = a0_v4529;
uint32_t a0_t4561 = a0_v4471;
int32_t a0_t4562 = a0_v4472;
a0_s4104 a0_t4559 = a0_f4268(a0_t4560,a0_t4561,a0_t4562);
a0_s4104 a0_v4563 = a0_t4559;
a0_s2151* a0_t4566 = a0_v4529;
a0_f3156(a0_t4566);
a0_unit a0_t4565 = {};
double a0_t4571;
{
a0_s4104 a0_t4570 = a0_v4542;
a0_s4104 a0_v8137 = a0_t4570;
a0_s4104 a0_t8146 = a0_v8137;
uint32_t a0_t8143 = a0_t8146.tag;
uint32_t a0_t8144 = (uint32_t)(1ULL);
bool a0_t8145 = a0_t8143==a0_t8144;
if (a0_t8145) {
a0_s4104 a0_t8149 = a0_v8137;
int32_t a0_t8148 = a0_t8149.payload.v1.a0_m7595;
a0_s4104 a0_t8140;__builtin_memset(&a0_t8140,0,sizeof(a0_t8140));
a0_t8140.tag=1U;
a0_t8140.payload.v1.a0_m7595=a0_t8148;
return a0_t8140;
}
a0_s4104 a0_t8151 = a0_v8137;
double a0_t8150 = a0_t8151.payload.v0.a0_m7593;
a0_t4571 = a0_t8150;goto a0_yield4571;
}
a0_yield4571:;
double a0_t4573;
{
a0_s4104 a0_t4572 = a0_v4563;
a0_s4104 a0_v8152 = a0_t4572;
a0_s4104 a0_t8161 = a0_v8152;
uint32_t a0_t8158 = a0_t8161.tag;
uint32_t a0_t8159 = (uint32_t)(1ULL);
bool a0_t8160 = a0_t8158==a0_t8159;
if (a0_t8160) {
a0_s4104 a0_t8164 = a0_v8152;
int32_t a0_t8163 = a0_t8164.payload.v1.a0_m7595;
a0_s4104 a0_t8155;__builtin_memset(&a0_t8155,0,sizeof(a0_t8155));
a0_t8155.tag=1U;
a0_t8155.payload.v1.a0_m7595=a0_t8163;
return a0_t8155;
}
a0_s4104 a0_t8166 = a0_v8152;
double a0_t8165 = a0_t8166.payload.v0.a0_m7593;
a0_t4573 = a0_t8165;goto a0_yield4573;
}
a0_yield4573:;
double a0_t4574 = a0_t4571-a0_t4573;
double a0_t4575 = (double)(2.0);
double a0_t4576 = a0_t4574/a0_t4575;
a0_s4104 a0_t4569;__builtin_memset(&a0_t4569,0,sizeof(a0_t4569));
a0_t4569.tag=0U;
a0_t4569.payload.v0.a0_m7593=a0_t4576;
return a0_t4569;
}
static a0_s2805 a0_f4578(a0_s2146* a0_v4579,uint64_t a0_v4580,double a0_v4581) {
a0_s2146* a0_t4585 = a0_v4579;
bool a0_t4584 = a0_f3115(a0_t4585);
bool a0_t4586 = !a0_t4584;
bool a0_t4592 = a0_t4586;
if (!a0_t4592) {
uint64_t a0_t4587 = a0_v4580;
a0_s2146* a0_t4588 = a0_v4579;
void *a0_p4589 = (uint8_t*)a0_t4588 + 8ULL;
a0_s2149 a0_t4589;
__builtin_memcpy(&a0_t4589,a0_p4589,sizeof(a0_t4589));
uint64_t a0_t4590 = a0_t4589.a0_m7550;
bool a0_t4591 = a0_t4587>=a0_t4590;
a0_t4592 = a0_t4591;
}
bool a0_t4602 = a0_t4592;
if (!a0_t4602) {
a0_s2146* a0_t4595 = a0_v4579;
void *a0_p4596 = (uint8_t*)a0_t4595 + 8ULL;
a0_s2149 a0_t4596;
__builtin_memcpy(&a0_t4596,a0_p4596,sizeof(a0_t4596));
a0_s2140* a0_t4597 = a0_t4596.a0_m7549;
uint64_t a0_t4598 = a0_v4580;
void *a0_p4599 = (uint8_t*)a0_t4597 + (intptr_t)a0_t4598 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t4599;
__builtin_memcpy(&a0_t4599,a0_p4599,sizeof(a0_t4599));
int32_t a0_t4600 = a0_t4599.a0_m2142;
bool a0_t4594 = a0_f2871(a0_t4600);
bool a0_t4601 = !a0_t4594;
a0_t4602 = a0_t4601;
}
bool a0_t4607 = a0_t4602;
if (!a0_t4607) {
double a0_t4605 = a0_v4581;
bool a0_t4604 = a0_f2882(a0_t4605);
bool a0_t4606 = !a0_t4604;
a0_t4607 = a0_t4606;
}
if (a0_t4607) {
int32_t a0_t4611 = a0_c2123;
a0_s2805 a0_t4610;__builtin_memset(&a0_t4610,0,sizeof(a0_t4610));
a0_t4610.tag=1U;
a0_t4610.payload.v1.a0_m7585=a0_t4611;
return a0_t4610;
}
a0_s2146* a0_t4618;
{
a0_s2146* a0_t4616 = a0_v4579;
void *a0_p4617 = (uint8_t*)a0_t4616 + 0ULL;
uint32_t a0_t4617;
__builtin_memcpy(&a0_t4617,a0_p4617,sizeof(a0_t4617));
a0_s2805 a0_t4615 = a0_f2803(a0_t4617);
a0_s2805 a0_v8167 = a0_t4615;
a0_s2805 a0_t8176 = a0_v8167;
uint32_t a0_t8173 = a0_t8176.tag;
uint32_t a0_t8174 = (uint32_t)(1ULL);
bool a0_t8175 = a0_t8173==a0_t8174;
if (a0_t8175) {
a0_s2805 a0_t8179 = a0_v8167;
int32_t a0_t8178 = a0_t8179.payload.v1.a0_m7585;
a0_s2805 a0_t8170;__builtin_memset(&a0_t8170,0,sizeof(a0_t8170));
a0_t8170.tag=1U;
a0_t8170.payload.v1.a0_m7585=a0_t8178;
return a0_t8170;
}
a0_s2805 a0_t8181 = a0_v8167;
a0_s2146* a0_t8180 = a0_t8181.payload.v0.a0_m7583;
a0_t4618 = a0_t8180;goto a0_yield4618;
}
a0_yield4618:;
a0_s2146* a0_v4619 = a0_t4618;
uint64_t a0_t4620 = (uint64_t)(0ULL);
uint64_t a0_v4621 = a0_t4620;
while (true) {
uint64_t a0_t4622 = a0_v4621;
a0_s2146* a0_t4623 = a0_v4579;
void *a0_p4624 = (uint8_t*)a0_t4623 + 8ULL;
a0_s2149 a0_t4624;
__builtin_memcpy(&a0_t4624,a0_p4624,sizeof(a0_t4624));
uint64_t a0_t4625 = a0_t4624.a0_m7550;
bool a0_t4626 = a0_t4622<a0_t4625;
if (!a0_t4626) break;
{
a0_s2146* a0_t4628 = a0_v4579;
void *a0_p4629 = (uint8_t*)a0_t4628 + 8ULL;
a0_s2149 a0_t4629;
__builtin_memcpy(&a0_t4629,a0_p4629,sizeof(a0_t4629));
a0_s2140* a0_t4630 = a0_t4629.a0_m7549;
uint64_t a0_t4631 = a0_v4621;
void *a0_p4632 = (uint8_t*)a0_t4630 + (intptr_t)a0_t4631 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t4632;
__builtin_memcpy(&a0_t4632,a0_p4632,sizeof(a0_t4632));
a0_s2140 a0_v4633 = a0_t4632;
a0_s2146* a0_t4636 = a0_v4619;
a0_s2140 a0_t4637 = a0_v4633;
int32_t a0_t4638 = a0_t4637.a0_m2142;
a0_s2140 a0_t4639 = a0_v4633;
uint32_t a0_t4640 = a0_t4639.a0_m2143;
a0_s2140 a0_t4641 = a0_v4633;
uint32_t a0_t4642 = a0_t4641.a0_m2144;
a0_s2140 a0_t4643 = a0_v4633;
double a0_t4644 = a0_t4643.a0_m2145;
int32_t a0_t4635 = a0_f3009(a0_t4636,a0_t4638,a0_t4640,a0_t4642,a0_t4644);
int32_t a0_v4645 = a0_t4635;
int32_t a0_t4646 = a0_v4645;
int32_t a0_t4647 = (int32_t)(0ULL);
bool a0_t4648 = a0_t4646==a0_t4647;
bool a0_t4652 = a0_t4648;
if (a0_t4652) {
uint64_t a0_t4649 = a0_v4580;
uint64_t a0_t4650 = a0_v4621;
bool a0_t4651 = a0_t4649==a0_t4650;
a0_t4652 = a0_t4651;
}
if (a0_t4652) {
void *a0_p4654 = (void*)&a0_v4645;
a0_s2146* a0_t4657 = a0_v4619;
a0_s2140 a0_t4658 = a0_v4633;
int32_t a0_t4659 = a0_t4658.a0_m2142;
a0_s2140 a0_t4660 = a0_v4633;
uint32_t a0_t4661 = a0_t4660.a0_m2143;
a0_s2140 a0_t4662 = a0_v4633;
uint32_t a0_t4663 = a0_t4662.a0_m2144;
double a0_t4664 = a0_v4581;
int32_t a0_t4656 = a0_f3009(a0_t4657,a0_t4659,a0_t4661,a0_t4663,a0_t4664);
__builtin_memcpy(a0_p4654,&a0_t4656,sizeof(a0_t4656));
}
int32_t a0_t4667 = a0_v4645;
int32_t a0_t4668 = (int32_t)(0ULL);
bool a0_t4669 = a0_t4667!=a0_t4668;
if (a0_t4669) {
a0_s2146* a0_t4673 = a0_v4619;
a0_f2849(a0_t4673);
a0_unit a0_t4672 = {};
int32_t a0_t4677 = a0_v4645;
a0_s2805 a0_t4676;__builtin_memset(&a0_t4676,0,sizeof(a0_t4676));
a0_t4676.tag=1U;
a0_t4676.payload.v1.a0_m7585=a0_t4677;
return a0_t4676;
}
void *a0_p4680 = (void*)&a0_v4621;
uint64_t a0_t4680;
__builtin_memcpy(&a0_t4680,a0_p4680,sizeof(a0_t4680));
uint64_t a0_t4681 = (uint64_t)(1ULL);
uint64_t a0_t4682 = (uint64_t)((uint64_t)a0_t4680+(uint64_t)a0_t4681);
__builtin_memcpy(a0_p4680,&a0_t4682,sizeof(a0_t4682));
}
}
a0_s2146* a0_t4686 = a0_v4619;
a0_s2805 a0_t4685;__builtin_memset(&a0_t4685,0,sizeof(a0_t4685));
a0_t4685.tag=0U;
a0_t4685.payload.v0.a0_m7583=a0_t4686;
return a0_t4685;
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
a0_t936.payload.v1.a0_m7599=a0_t937;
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
a0_t951.payload.v1.a0_m7599=a0_t952;
return a0_t951;
}
uint64_t a0_t958 = (uint64_t)(0ULL);
a0_a7557 a0_t957;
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
a0_t980.payload.v1.a0_m7599=a0_t981;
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
a0_t997.payload.v1.a0_m7599=a0_t998;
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
a0_t1032.payload.v0.a0_m7597=a0_t1033;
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
a0_t1235.payload.v1.a0_m7603=a0_t1236;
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
a0_t1275.payload.v1.a0_m7603=a0_t1276;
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
a0_t1296.payload.v1.a0_m7603=a0_t1297;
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
a0_t1323.payload.v0.a0_m7601=a0_t1325;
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
a0_t1362.payload.v1.a0_m7603=a0_t1363;
return a0_t1362;
}
uint8_t* a0_t1370;
{
uint64_t a0_t1368 = a0_v1349;
uint64_t a0_t1369 = a0_v1350;
a0_s1223 a0_t1367 = a0_f1220(a0_t1368,a0_t1369);
a0_s1223 a0_v8191 = a0_t1367;
a0_s1223 a0_t8200 = a0_v8191;
uint32_t a0_t8197 = a0_t8200.tag;
uint32_t a0_t8198 = (uint32_t)(1ULL);
bool a0_t8199 = a0_t8197==a0_t8198;
if (a0_t8199) {
a0_s1223 a0_t8203 = a0_v8191;
int32_t a0_t8202 = a0_t8203.payload.v1.a0_m7603;
a0_s1223 a0_t8194;__builtin_memset(&a0_t8194,0,sizeof(a0_t8194));
a0_t8194.tag=1U;
a0_t8194.payload.v1.a0_m7603=a0_t8202;
return a0_t8194;
}
a0_s1223 a0_t8205 = a0_v8191;
uint8_t* a0_t8204 = a0_t8205.payload.v0.a0_m7601;
a0_t1370 = a0_t8204;goto a0_yield1370;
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
a0_t1398.payload.v0.a0_m7601=a0_t1399;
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
a0_t1421.payload.v1.a0_m7607=a0_t1422;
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
a0_t1437.payload.v1.a0_m7607=a0_t1438;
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
a0_t1442.payload.v0.a0_m7605=a0_t1443;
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
a0_t1485.payload.v1.a0_m7607=a0_t1486;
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
a0_t1490.payload.v0.a0_m7605=a0_t1491;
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
a0_t1586.payload.v1.a0_m7603=a0_t1587;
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
a0_t1622.payload.v1.a0_m7603=a0_t1623;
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
a0_t1644.payload.v0.a0_m7601=a0_t1645;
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
a0_t1720.payload.v1.a0_m7603=a0_t1721;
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
a0_t1752.payload.v1.a0_m7603=a0_t1753;
return a0_t1752;
}
uint8_t* a0_t1761;
{
a0_s1401* a0_t1758 = a0_v1699;
uint64_t a0_t1759 = a0_v1702;
uint64_t a0_t1760 = a0_v1703;
a0_s1223 a0_t1757 = a0_f1554(a0_t1758,a0_t1759,a0_t1760);
a0_s1223 a0_v8206 = a0_t1757;
a0_s1223 a0_t8215 = a0_v8206;
uint32_t a0_t8212 = a0_t8215.tag;
uint32_t a0_t8213 = (uint32_t)(1ULL);
bool a0_t8214 = a0_t8212==a0_t8213;
if (a0_t8214) {
a0_s1223 a0_t8218 = a0_v8206;
int32_t a0_t8217 = a0_t8218.payload.v1.a0_m7603;
a0_s1223 a0_t8209;__builtin_memset(&a0_t8209,0,sizeof(a0_t8209));
a0_t8209.tag=1U;
a0_t8209.payload.v1.a0_m7603=a0_t8217;
return a0_t8209;
}
a0_s1223 a0_t8220 = a0_v8206;
uint8_t* a0_t8219 = a0_t8220.payload.v0.a0_m7601;
a0_t1761 = a0_t8219;goto a0_yield1761;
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
a0_t1785.payload.v0.a0_m7601=a0_t1786;
return a0_t1785;
}
static a0_s1801 a0_f1799(uint64_t a0_v1800) {
a0_s1401 a0_t1806;
{
uint64_t a0_t1805 = a0_v1800;
a0_s1409 a0_t1804 = a0_f1407(a0_t1805);
a0_s1409 a0_v8221 = a0_t1804;
a0_s1409 a0_t8230 = a0_v8221;
uint32_t a0_t8227 = a0_t8230.tag;
uint32_t a0_t8228 = (uint32_t)(1ULL);
bool a0_t8229 = a0_t8227==a0_t8228;
if (a0_t8229) {
a0_s1409 a0_t8233 = a0_v8221;
int32_t a0_t8232 = a0_t8233.payload.v1.a0_m7607;
a0_s1801 a0_t8224;__builtin_memset(&a0_t8224,0,sizeof(a0_t8224));
a0_t8224.tag=1U;
a0_t8224.payload.v1.a0_m7611=a0_t8232;
return a0_t8224;
}
a0_s1409 a0_t8235 = a0_v8221;
a0_s1401 a0_t8234 = a0_t8235.payload.v0.a0_m7605;
a0_t1806 = a0_t8234;goto a0_yield1806;
}
a0_yield1806:;
a0_s1401 a0_v1807 = a0_t1806;
a0_s1797 a0_t1809 = a0_f8236();
a0_s1797 a0_v1810 = a0_t1809;
a0_s1401 a0_t1815 = a0_v1807;
a0_s1797 a0_t1817 = a0_v1810;
a0_s1794 a0_t1813;
a0_t1813.a0_m1796 = a0_t1815;
a0_t1813.a0_m1798 = a0_t1817;
a0_s1801 a0_t1812;__builtin_memset(&a0_t1812,0,sizeof(a0_t1812));
a0_t1812.tag=0U;
a0_t1812.payload.v0.a0_m7609=a0_t1813;
return a0_t1812;
}
static a0_s1801 a0_f1819(uint8_t* a0_v1820,uint64_t a0_v1821) {
a0_s1401 a0_t1827;
{
uint8_t* a0_t1825 = a0_v1820;
uint64_t a0_t1826 = a0_v1821;
a0_s1409 a0_t1824 = a0_f1453(a0_t1825,a0_t1826);
a0_s1409 a0_v8247 = a0_t1824;
a0_s1409 a0_t8256 = a0_v8247;
uint32_t a0_t8253 = a0_t8256.tag;
uint32_t a0_t8254 = (uint32_t)(1ULL);
bool a0_t8255 = a0_t8253==a0_t8254;
if (a0_t8255) {
a0_s1409 a0_t8259 = a0_v8247;
int32_t a0_t8258 = a0_t8259.payload.v1.a0_m7607;
a0_s1801 a0_t8250;__builtin_memset(&a0_t8250,0,sizeof(a0_t8250));
a0_t8250.tag=1U;
a0_t8250.payload.v1.a0_m7611=a0_t8258;
return a0_t8250;
}
a0_s1409 a0_t8261 = a0_v8247;
a0_s1401 a0_t8260 = a0_t8261.payload.v0.a0_m7605;
a0_t1827 = a0_t8260;goto a0_yield1827;
}
a0_yield1827:;
a0_s1401 a0_v1828 = a0_t1827;
a0_s1797 a0_t1830 = a0_f8236();
a0_s1797 a0_v1831 = a0_t1830;
a0_s1401 a0_t1836 = a0_v1828;
a0_s1797 a0_t1838 = a0_v1831;
a0_s1794 a0_t1834;
a0_t1834.a0_m1796 = a0_t1836;
a0_t1834.a0_m1798 = a0_t1838;
a0_s1801 a0_t1833;__builtin_memset(&a0_t1833,0,sizeof(a0_t1833));
a0_t1833.tag=0U;
a0_t1833.payload.v0.a0_m7609=a0_t1834;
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
a0_f8264(a0_t1857);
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
a0_s1223 a0_v8285 = a0_t1891;
a0_s1223 a0_t8294 = a0_v8285;
uint32_t a0_t8291 = a0_t8294.tag;
uint32_t a0_t8292 = (uint32_t)(1ULL);
bool a0_t8293 = a0_t8291==a0_t8292;
if (a0_t8293) {
a0_s1223 a0_t8297 = a0_v8285;
int32_t a0_t8296 = a0_t8297.payload.v1.a0_m7603;
a0_s1223 a0_t8288;__builtin_memset(&a0_t8288,0,sizeof(a0_t8288));
a0_t8288.tag=1U;
a0_t8288.payload.v1.a0_m7603=a0_t8296;
return a0_t8288;
}
a0_s1223 a0_t8299 = a0_v8285;
uint8_t* a0_t8298 = a0_t8299.payload.v0.a0_m7601;
a0_t1898 = a0_t8298;goto a0_yield1898;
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
bool a0_t1911 = a0_f8300(a0_t1915,a0_t1916);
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
a0_t1925.payload.v1.a0_m7603=a0_t1926;
return a0_t1925;
}
uint8_t* a0_t1931 = a0_v1899;
a0_s1223 a0_t1930;__builtin_memset(&a0_t1930,0,sizeof(a0_t1930));
a0_t1930.tag=0U;
a0_t1930.payload.v0.a0_m7601=a0_t1931;
return a0_t1930;
}
static a0_s1938 a0_f1933(a0_s1794* a0_v1934,uint8_t* a0_v1935,uint64_t a0_v1936,uint64_t a0_v1937) {
a0_s1794* a0_t1940 = a0_v1934;
void *a0_p1941 = (uint8_t*)a0_t1940 + 32ULL;
a0_s1797 a0_t1941;
__builtin_memcpy(&a0_t1941,a0_p1941,sizeof(a0_t1941));
uint64_t a0_t1942 = a0_t1941.a0_m7554;
uint64_t a0_t1943 = (uint64_t)(0ULL);
bool a0_t1944 = a0_t1942==a0_t1943;
if (a0_t1944) {
int32_t a0_t1948 = a0_c1105;
a0_s1938 a0_t1947;__builtin_memset(&a0_t1947,0,sizeof(a0_t1947));
a0_t1947.tag=1U;
a0_t1947.payload.v1.a0_m7561=a0_t1948;
return a0_t1947;
}
a0_s1794* a0_t1951 = a0_v1934;
void *a0_p1952 = (uint8_t*)a0_t1951 + 32ULL;
a0_s1797 a0_t1952;
__builtin_memcpy(&a0_t1952,a0_p1952,sizeof(a0_t1952));
a0_s1788* a0_t1953 = a0_t1952.a0_m7552;
a0_s1794* a0_t1954 = a0_v1934;
void *a0_p1955 = (uint8_t*)a0_t1954 + 32ULL;
a0_s1797 a0_t1955;
__builtin_memcpy(&a0_t1955,a0_p1955,sizeof(a0_t1955));
uint64_t a0_t1956 = a0_t1955.a0_m7554;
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
a0_t1977.payload.v1.a0_m7561=a0_t1978;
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
a0_t1993.payload.v0.a0_m7559=a0_t1994;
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
a0_t2008.payload.v1.a0_m7603=a0_t2009;
return a0_t2008;
}
a0_s1794* a0_t2012 = a0_v1997;
void *a0_p2013 = (uint8_t*)a0_t2012 + 32ULL;
a0_s1797 a0_t2013;
__builtin_memcpy(&a0_t2013,a0_p2013,sizeof(a0_t2013));
uint64_t a0_t2014 = a0_t2013.a0_m7554;
uint64_t a0_t2015 = (uint64_t)(0ULL);
bool a0_t2016 = a0_t2014==a0_t2015;
if (a0_t2016) {
int32_t a0_t2020 = a0_c1105;
a0_s1223 a0_t2019;__builtin_memset(&a0_t2019,0,sizeof(a0_t2019));
a0_t2019.tag=1U;
a0_t2019.payload.v1.a0_m7603=a0_t2020;
return a0_t2019;
}
a0_s1794* a0_t2023 = a0_v1997;
void *a0_p2024 = (uint8_t*)a0_t2023 + 32ULL;
a0_s1797 a0_t2024;
__builtin_memcpy(&a0_t2024,a0_p2024,sizeof(a0_t2024));
uint64_t a0_t2025 = a0_t2024.a0_m7554;
uint64_t a0_t2026 = (uint64_t)(1ULL);
uint64_t a0_t2027 = (uint64_t)((uint64_t)a0_t2025-(uint64_t)a0_t2026);
uint64_t a0_v2028 = a0_t2027;
a0_s1794* a0_t2029 = a0_v1997;
void *a0_p2030 = (uint8_t*)a0_t2029 + 32ULL;
a0_s1797 a0_t2030;
__builtin_memcpy(&a0_t2030,a0_p2030,sizeof(a0_t2030));
a0_s1788* a0_t2031 = a0_t2030.a0_m7552;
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
a0_t2051.payload.v1.a0_m7603=a0_t2052;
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
a0_t2072.payload.v1.a0_m7603=a0_t2073;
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
a0_s1788* a0_t2085 = a0_t2084.a0_m7552;
uint64_t a0_t2086 = a0_v2028;
void *a0_p2087 = (uint8_t*)a0_t2085 + (intptr_t)a0_t2086 * (intptr_t)sizeof(a0_s1788);
void *a0_p2088 = (uint8_t*)a0_p2087 + 8ULL;
uint64_t a0_t2089 = a0_v2000;
__builtin_memcpy(a0_p2088,&a0_t2089,sizeof(a0_t2089));
uint8_t* a0_t2093 = a0_v1998;
a0_s1223 a0_t2092;__builtin_memset(&a0_t2092,0,sizeof(a0_t2092));
a0_t2092.tag=0U;
a0_t2092.payload.v0.a0_m7601=a0_t2093;
return a0_t2092;
}
static void a0_f5186(float* a0_v5189,a0_s4697* a0_v5191,double a0_v5192) {
uint32_t a0_t5194 = (uint32_t)(0ULL);
uint32_t a0_v5195 = a0_t5194;
while (true) {
uint32_t a0_t5196 = a0_v5195;
uint32_t a0_t5197 = a0_c5175;
bool a0_t5198 = a0_t5196<a0_t5197;
if (!a0_t5198) break;
{
uint32_t a0_t5200 = a0_v5195;
double a0_t5201 = (double)a0_t5200;
double a0_v5202 = a0_t5201;
double a0_t5203 = a0_v5192;
double a0_t5204 = (double)(0.127);
double a0_t5205 = (double)(0.024);
double a0_t5206 = a0_v5202;
double a0_t5207 = a0_t5205*a0_t5206;
double a0_t5208 = a0_t5204+a0_t5207;
double a0_t5209 = a0_t5203*a0_t5208;
a0_s4697* a0_t5210 = a0_v5191;
void *a0_p5211 = (uint8_t*)a0_t5210 + 160ULL;
uint32_t a0_t5212 = (uint32_t)(1ULL);
uint32_t a0_t5213 = a0_v5195;
uint32_t a0_t5214 = (uint32_t)((uint64_t)a0_t5212+(uint64_t)a0_t5213);
if((uint64_t)a0_t5214>=12ULL)__builtin_trap();
void *a0_p5215 = (uint8_t*)a0_p5211 + (intptr_t)a0_t5214 * (intptr_t)sizeof(double);
double a0_t5215;
__builtin_memcpy(&a0_t5215,a0_p5215,sizeof(a0_t5215));
double a0_t5216 = (double)(0.51);
double a0_t5217 = a0_t5215*a0_t5216;
double a0_t5218 = a0_t5209+a0_t5217;
double a0_v5219 = a0_t5218;
uint32_t a0_t5220 = (uint32_t)(0ULL);
uint32_t a0_v5221 = a0_t5220;
while (true) {
uint32_t a0_t5222 = a0_v5221;
uint32_t a0_t5223 = a0_c5177;
bool a0_t5224 = a0_t5222<=a0_t5223;
if (!a0_t5224) break;
{
uint32_t a0_t5226 = a0_v5221;
double a0_t5227 = (double)a0_t5226;
uint32_t a0_t5228 = a0_c5177;
double a0_t5229 = (double)a0_t5228;
double a0_t5230 = a0_t5227/a0_t5229;
double a0_v5231 = a0_t5230;
double a0_t5232 = (double)(0.16);
double a0_t5235 = (double)(5.36);
double a0_t5236 = a0_v5231;
double a0_t5237 = a0_t5235*a0_t5236;
double a0_t5238 = (double)(1.57);
double a0_t5239 = a0_t5237-a0_t5238;
double a0_t5240 = (double)(0.42);
double a0_t5243 = a0_v5219;
double a0_t5242 = sin(a0_t5243);
double a0_t5244 = a0_t5240*a0_t5242;
double a0_t5245 = a0_t5239+a0_t5244;
double a0_t5246 = a0_v5202;
double a0_t5247 = (double)(0.6);
double a0_t5248 = a0_t5246*a0_t5247;
double a0_t5249 = a0_t5245+a0_t5248;
double a0_t5234 = sin(a0_t5249);
double a0_t5250 = a0_t5232*a0_t5234;
double a0_v5251 = a0_t5250;
double a0_t5252 = (double)(0.092);
double a0_t5255 = (double)(5.8);
double a0_t5256 = a0_v5231;
double a0_t5257 = a0_t5255*a0_t5256;
double a0_t5258 = a0_v5219;
double a0_t5259 = a0_t5257+a0_t5258;
double a0_t5260 = (double)(1.1);
double a0_t5261 = a0_v5202;
double a0_t5262 = a0_t5260*a0_t5261;
double a0_t5263 = a0_t5259+a0_t5262;
double a0_t5254 = cos(a0_t5263);
double a0_t5264 = a0_t5252*a0_t5254;
double a0_v5265 = a0_t5264;
double a0_t5266 = (double)(0.046);
double a0_t5269 = (double)(8.1);
double a0_t5270 = a0_v5231;
double a0_t5271 = a0_t5269*a0_t5270;
double a0_t5272 = a0_v5202;
double a0_t5273 = (double)(0.45);
double a0_t5274 = a0_t5272*a0_t5273;
double a0_t5275 = a0_t5271-a0_t5274;
double a0_t5276 = (double)(0.74);
double a0_t5277 = a0_v5219;
double a0_t5278 = a0_t5276*a0_t5277;
double a0_t5279 = a0_t5275+a0_t5278;
a0_s4697* a0_t5280 = a0_v5191;
void *a0_p5281 = (uint8_t*)a0_t5280 + 160ULL;
int64_t a0_t5282 = (int64_t)(1ULL);
if((uint64_t)a0_t5282>=12ULL)__builtin_trap();
void *a0_p5283 = (uint8_t*)a0_p5281 + (intptr_t)a0_t5282 * (intptr_t)sizeof(double);
double a0_t5283;
__builtin_memcpy(&a0_t5283,a0_p5283,sizeof(a0_t5283));
double a0_t5284 = a0_t5279+a0_t5283;
double a0_t5268 = sin(a0_t5284);
double a0_t5285 = a0_t5266*a0_t5268;
double a0_v5286 = a0_t5285;
uint32_t a0_t5287 = (uint32_t)(2ULL);
uint32_t a0_t5288 = a0_v5195;
uint32_t a0_t5289 = a0_c5177;
uint32_t a0_t5290 = (uint32_t)(1ULL);
uint32_t a0_t5291 = (uint32_t)((uint64_t)a0_t5289+(uint64_t)a0_t5290);
uint32_t a0_t5292 = (uint32_t)((uint64_t)a0_t5288*(uint64_t)a0_t5291);
uint32_t a0_t5293 = a0_v5221;
uint32_t a0_t5294 = (uint32_t)((uint64_t)a0_t5292+(uint64_t)a0_t5293);
uint32_t a0_t5295 = (uint32_t)((uint64_t)a0_t5287*(uint64_t)a0_t5294);
uint32_t a0_v5296 = a0_t5295;
float* a0_t5297 = a0_v5189;
uint32_t a0_t5298 = a0_v5296;
void *a0_p5299 = (uint8_t*)a0_t5297 + (intptr_t)a0_t5298 * (intptr_t)sizeof(float);
double a0_t5300 = (double)(0.49);
double a0_t5301 = (double)(0.093);
double a0_t5302 = a0_v5202;
double a0_t5303 = a0_t5301*a0_t5302;
double a0_t5304 = a0_t5300+a0_t5303;
double a0_t5305 = (double)(0.036);
a0_s4697* a0_t5306 = a0_v5191;
void *a0_p5307 = (uint8_t*)a0_t5306 + 160ULL;
uint32_t a0_t5308 = a0_v5195;
uint32_t a0_t5309 = (uint32_t)(2ULL);
uint32_t a0_t5310 = (uint32_t)((uint64_t)a0_t5308+(uint64_t)a0_t5309);
if((uint64_t)a0_t5310>=12ULL)__builtin_trap();
void *a0_p5311 = (uint8_t*)a0_p5307 + (intptr_t)a0_t5310 * (intptr_t)sizeof(double);
double a0_t5311;
__builtin_memcpy(&a0_t5311,a0_p5311,sizeof(a0_t5311));
double a0_t5312 = a0_t5305*a0_t5311;
double a0_t5313 = a0_t5304+a0_t5312;
double a0_t5314 = a0_v5251;
double a0_t5315 = a0_t5313+a0_t5314;
double a0_t5316 = a0_v5265;
double a0_t5317 = a0_t5315+a0_t5316;
double a0_t5318 = a0_v5286;
double a0_t5319 = a0_t5317+a0_t5318;
float a0_t5320 = (float)a0_t5319;
__builtin_memcpy(a0_p5299,&a0_t5320,sizeof(a0_t5320));
float* a0_t5322 = a0_v5189;
uint32_t a0_t5323 = a0_v5296;
uint32_t a0_t5324 = (uint32_t)(1ULL);
uint32_t a0_t5325 = (uint32_t)((uint64_t)a0_t5323+(uint64_t)a0_t5324);
void *a0_p5326 = (uint8_t*)a0_t5322 + (intptr_t)a0_t5325 * (intptr_t)sizeof(float);
double a0_t5327 = (double)(0.151);
double a0_t5330 = (double)(6.3);
double a0_t5331 = a0_v5231;
double a0_t5332 = a0_t5330*a0_t5331;
double a0_t5333 = (double)(0.73);
double a0_t5334 = a0_v5219;
double a0_t5335 = a0_t5333*a0_t5334;
double a0_t5336 = a0_t5332+a0_t5335;
double a0_t5337 = a0_v5202;
double a0_t5338 = a0_t5336+a0_t5337;
double a0_t5329 = sin(a0_t5338);
double a0_t5339 = a0_t5327*a0_t5329;
double a0_t5340 = (double)(0.033);
a0_s4697* a0_t5341 = a0_v5191;
void *a0_p5342 = (uint8_t*)a0_t5341 + 160ULL;
uint32_t a0_t5343 = (uint32_t)(2ULL);
uint32_t a0_t5344 = a0_v5195;
uint32_t a0_t5345 = (uint32_t)((uint64_t)a0_t5343+(uint64_t)a0_t5344);
if((uint64_t)a0_t5345>=12ULL)__builtin_trap();
void *a0_p5346 = (uint8_t*)a0_p5342 + (intptr_t)a0_t5345 * (intptr_t)sizeof(double);
double a0_t5346;
__builtin_memcpy(&a0_t5346,a0_p5346,sizeof(a0_t5346));
double a0_t5347 = a0_t5340*a0_t5346;
double a0_t5348 = a0_t5339+a0_t5347;
float a0_t5349 = (float)a0_t5348;
__builtin_memcpy(a0_p5326,&a0_t5349,sizeof(a0_t5349));
void *a0_p5351 = (void*)&a0_v5221;
uint32_t a0_t5351;
__builtin_memcpy(&a0_t5351,a0_p5351,sizeof(a0_t5351));
uint32_t a0_t5352 = (uint32_t)(1ULL);
uint32_t a0_t5353 = (uint32_t)((uint64_t)a0_t5351+(uint64_t)a0_t5352);
__builtin_memcpy(a0_p5351,&a0_t5353,sizeof(a0_t5353));
}
}
void *a0_p5355 = (void*)&a0_v5195;
uint32_t a0_t5355;
__builtin_memcpy(&a0_t5355,a0_p5355,sizeof(a0_t5355));
uint32_t a0_t5356 = (uint32_t)(1ULL);
uint32_t a0_t5357 = (uint32_t)((uint64_t)a0_t5355+(uint64_t)a0_t5356);
__builtin_memcpy(a0_p5355,&a0_t5357,sizeof(a0_t5357));
}
}
}
static double a0_f5368(double a0_v5369,double a0_v5370,bool a0_v5371) {
double a0_t5373;
bool a0_t5374 = a0_v5371;
if (a0_t5374) {
double a0_t5376 = a0_c5365;
a0_t5373 = a0_t5376;goto a0_yield5373;
}
else {
{
double a0_t5380 = a0_c5363;
a0_t5373 = a0_t5380;goto a0_yield5373;
}
}
a0_yield5373:;
double a0_v5382 = a0_t5373;
double a0_t5383 = a0_v5370;
double a0_t5384 = (double)(0.0);
bool a0_t5385 = a0_t5383<a0_t5384;
bool a0_t5389 = a0_t5385;
if (!a0_t5389) {
double a0_t5386 = a0_v5369;
double a0_t5387 = a0_v5382;
bool a0_t5388 = a0_t5386<a0_t5387;
a0_t5389 = a0_t5388;
}
bool a0_t5393 = a0_t5389;
if (!a0_t5393) {
double a0_t5390 = a0_v5369;
double a0_t5391 = a0_v5370;
bool a0_t5392 = a0_t5390<a0_t5391;
a0_t5393 = a0_t5392;
}
if (a0_t5393) {
double a0_t5395 = (double)(0.0);
return a0_t5395;
}
bool a0_t5398 = a0_v5371;
bool a0_t5399 = !a0_t5398;
if (a0_t5399) {
double a0_t5401 = (double)(1.0);
return a0_t5401;
}
double a0_t5404;
double a0_t5405 = a0_v5370;
double a0_t5406 = a0_v5382;
bool a0_t5407 = a0_t5405>a0_t5406;
if (a0_t5407) {
double a0_t5409 = a0_v5370;
a0_t5404 = a0_t5409;goto a0_yield5404;
}
else {
{
double a0_t5413 = a0_v5382;
a0_t5404 = a0_t5413;goto a0_yield5404;
}
}
a0_yield5404:;
double a0_v5415 = a0_t5404;
double a0_t5418 = a0_v5369;
double a0_t5419 = a0_v5415;
double a0_t5420 = a0_t5418-a0_t5419;
double a0_t5421 = a0_c5367;
double a0_t5422 = a0_t5420/a0_t5421;
double a0_t5423 = (double)(0.0);
double a0_t5424 = (double)(1.0);
double a0_t5417 = a0_f4713(a0_t5422,a0_t5423,a0_t5424);
return a0_t5417;
}
static void a0_f5426(double* a0_v5427,double a0_v5428,double a0_v5429,double a0_v5430,double a0_v5431,bool a0_v5432) {
double a0_t5434;
bool a0_t5435 = a0_v5432;
if (a0_t5435) {
double a0_t5439 = a0_v5428;
double a0_t5440 = (double)(0.0);
double a0_t5441 = (double)(0.075);
double a0_t5438 = a0_f4713(a0_t5439,a0_t5440,a0_t5441);
a0_t5434 = a0_t5438;goto a0_yield5434;
}
else {
{
double a0_t5445 = (double)(0.0);
a0_t5434 = a0_t5445;goto a0_yield5434;
}
}
a0_yield5434:;
double a0_v5447 = a0_t5434;
double* a0_t5448 = a0_v5427;
int64_t a0_t5449 = (int64_t)(0ULL);
void *a0_p5450 = (uint8_t*)a0_t5448 + (intptr_t)a0_t5449 * (intptr_t)sizeof(double);
double a0_t5450;
__builtin_memcpy(&a0_t5450,a0_p5450,sizeof(a0_t5450));
double a0_t5451 = a0_v5447;
double a0_t5452 = a0_v5431;
double a0_t5453 = a0_t5451*a0_t5452;
double a0_t5454 = (double)(0.01);
double a0_t5455 = a0_t5453*a0_t5454;
double a0_t5456 = a0_t5450+a0_t5455;
__builtin_memcpy(a0_p5450,&a0_t5456,sizeof(a0_t5456));
double* a0_t5457 = a0_v5427;
int64_t a0_t5458 = (int64_t)(0ULL);
void *a0_p5459 = (uint8_t*)a0_t5457 + (intptr_t)a0_t5458 * (intptr_t)sizeof(double);
double a0_t5459;
__builtin_memcpy(&a0_t5459,a0_p5459,sizeof(a0_t5459));
double a0_t5460 = (double)(999990.0);
bool a0_t5461 = a0_t5459>a0_t5460;
if (a0_t5461) {
double* a0_t5463 = a0_v5427;
int64_t a0_t5464 = (int64_t)(0ULL);
void *a0_p5465 = (uint8_t*)a0_t5463 + (intptr_t)a0_t5464 * (intptr_t)sizeof(double);
double a0_t5466 = (double)(0.0);
__builtin_memcpy(a0_p5465,&a0_t5466,sizeof(a0_t5466));
}
double a0_t5469 = (double)(1.0);
double a0_t5472 = (double)(8.5);
double a0_t5473 = -a0_t5472;
double a0_t5474 = a0_v5447;
double a0_t5475 = a0_t5473*a0_t5474;
double a0_t5471 = exp(a0_t5475);
double a0_t5476 = a0_t5469-a0_t5471;
double a0_v5477 = a0_t5476;
double* a0_t5478 = a0_v5427;
int64_t a0_t5479 = (int64_t)(2ULL);
void *a0_p5480 = (uint8_t*)a0_t5478 + (intptr_t)a0_t5479 * (intptr_t)sizeof(double);
double a0_t5480;
__builtin_memcpy(&a0_t5480,a0_p5480,sizeof(a0_t5480));
double a0_t5481 = a0_v5429;
double* a0_t5482 = a0_v5427;
int64_t a0_t5483 = (int64_t)(2ULL);
void *a0_p5484 = (uint8_t*)a0_t5482 + (intptr_t)a0_t5483 * (intptr_t)sizeof(double);
double a0_t5484;
__builtin_memcpy(&a0_t5484,a0_p5484,sizeof(a0_t5484));
double a0_t5485 = a0_t5481-a0_t5484;
double a0_t5486 = a0_v5477;
double a0_t5487 = a0_t5485*a0_t5486;
double a0_t5488 = a0_t5480+a0_t5487;
__builtin_memcpy(a0_p5480,&a0_t5488,sizeof(a0_t5488));
double* a0_t5489 = a0_v5427;
int64_t a0_t5490 = (int64_t)(3ULL);
void *a0_p5491 = (uint8_t*)a0_t5489 + (intptr_t)a0_t5490 * (intptr_t)sizeof(double);
double a0_t5491;
__builtin_memcpy(&a0_t5491,a0_p5491,sizeof(a0_t5491));
double a0_t5492 = a0_v5430;
double* a0_t5493 = a0_v5427;
int64_t a0_t5494 = (int64_t)(3ULL);
void *a0_p5495 = (uint8_t*)a0_t5493 + (intptr_t)a0_t5494 * (intptr_t)sizeof(double);
double a0_t5495;
__builtin_memcpy(&a0_t5495,a0_p5495,sizeof(a0_t5495));
double a0_t5496 = a0_t5492-a0_t5495;
double a0_t5497 = a0_v5477;
double a0_t5498 = a0_t5496*a0_t5497;
double a0_t5499 = a0_t5491+a0_t5498;
__builtin_memcpy(a0_p5491,&a0_t5499,sizeof(a0_t5499));
double* a0_t5500 = a0_v5427;
int64_t a0_t5501 = (int64_t)(4ULL);
void *a0_p5502 = (uint8_t*)a0_t5500 + (intptr_t)a0_t5501 * (intptr_t)sizeof(double);
double a0_t5503;
bool a0_t5504 = a0_v5432;
if (a0_t5504) {
double* a0_t5506 = a0_v5427;
int64_t a0_t5507 = (int64_t)(4ULL);
void *a0_p5508 = (uint8_t*)a0_t5506 + (intptr_t)a0_t5507 * (intptr_t)sizeof(double);
double a0_t5508;
__builtin_memcpy(&a0_t5508,a0_p5508,sizeof(a0_t5508));
double a0_t5511 = (double)(3.4);
double a0_t5512 = -a0_t5511;
double a0_t5513 = a0_v5447;
double a0_t5514 = a0_t5512*a0_t5513;
double a0_t5510 = exp(a0_t5514);
double a0_t5515 = a0_t5508*a0_t5510;
a0_t5503 = a0_t5515;goto a0_yield5503;
}
else {
{
double a0_t5519 = (double)(0.0);
a0_t5503 = a0_t5519;goto a0_yield5503;
}
}
a0_yield5503:;
__builtin_memcpy(a0_p5502,&a0_t5503,sizeof(a0_t5503));
double* a0_t5522 = a0_v5427;
int64_t a0_t5523 = (int64_t)(7ULL);
void *a0_p5524 = (uint8_t*)a0_t5522 + (intptr_t)a0_t5523 * (intptr_t)sizeof(double);
double a0_t5525;
bool a0_t5526 = a0_v5432;
if (a0_t5526) {
double* a0_t5530 = a0_v5427;
int64_t a0_t5531 = (int64_t)(7ULL);
void *a0_p5532 = (uint8_t*)a0_t5530 + (intptr_t)a0_t5531 * (intptr_t)sizeof(double);
double a0_t5532;
__builtin_memcpy(&a0_t5532,a0_p5532,sizeof(a0_t5532));
double a0_t5533 = a0_v5447;
double a0_t5534 = (double)(0.74);
double a0_t5535 = a0_t5533/a0_t5534;
double a0_t5536 = a0_t5532+a0_t5535;
double a0_t5537 = (double)(0.0);
double a0_t5538 = (double)(1.0);
double a0_t5529 = a0_f4713(a0_t5536,a0_t5537,a0_t5538);
a0_t5525 = a0_t5529;goto a0_yield5525;
}
else {
{
double a0_t5542 = (double)(1.0);
a0_t5525 = a0_t5542;goto a0_yield5525;
}
}
a0_yield5525:;
__builtin_memcpy(a0_p5524,&a0_t5525,sizeof(a0_t5525));
}
static uint8_t a0_f6275(uint8_t a0_v6276,uint32_t a0_v6277) {
uint8_t a0_t6279 = a0_v6276;
uint32_t a0_t6280 = (uint32_t)a0_t6279;
uint32_t a0_t6281 = a0_v6277;
uint32_t a0_t6282 = (uint32_t)((uint64_t)a0_t6280+(uint64_t)a0_t6281);
uint32_t a0_v6283 = a0_t6282;
uint32_t a0_t6284 = a0_v6283;
uint32_t a0_t6285 = (uint32_t)(255ULL);
bool a0_t6286 = a0_t6284>=a0_t6285;
if (a0_t6286) {
uint8_t a0_t6288 = (uint8_t)(255ULL);
return a0_t6288;
}
uint32_t a0_t6291 = a0_v6283;
uint8_t a0_t6292 = (uint8_t)a0_t6291;
return a0_t6292;
}
static void a0_f6294(a0_s6259* a0_v6296,int32_t a0_v6297,int32_t a0_v6298,a0_s6265 a0_v6299,double a0_v6300) {
int32_t a0_t6302 = a0_v6297;
uint32_t a0_t6303 = (uint32_t)a0_t6302;
a0_s6259* a0_t6304 = a0_v6296;
void *a0_p6305 = (uint8_t*)a0_t6304 + 8ULL;
uint32_t a0_t6305;
__builtin_memcpy(&a0_t6305,a0_p6305,sizeof(a0_t6305));
bool a0_t6306 = a0_t6303>=a0_t6305;
bool a0_t6312 = a0_t6306;
if (!a0_t6312) {
int32_t a0_t6307 = a0_v6298;
uint32_t a0_t6308 = (uint32_t)a0_t6307;
a0_s6259* a0_t6309 = a0_v6296;
void *a0_p6310 = (uint8_t*)a0_t6309 + 8ULL;
uint32_t a0_t6310;
__builtin_memcpy(&a0_t6310,a0_p6310,sizeof(a0_t6310));
bool a0_t6311 = a0_t6308>=a0_t6310;
a0_t6312 = a0_t6311;
}
bool a0_t6316 = a0_t6312;
if (!a0_t6316) {
double a0_t6313 = a0_v6300;
double a0_t6314 = (double)(0.5);
bool a0_t6315 = a0_t6313<a0_t6314;
a0_t6316 = a0_t6315;
}
if (a0_t6316) {
return;
}
double a0_t6320 = (double)(2.0);
int32_t a0_t6321 = a0_v6297;
double a0_t6322 = (double)a0_t6321;
double a0_t6323 = a0_t6320*a0_t6322;
a0_s6259* a0_t6324 = a0_v6296;
void *a0_p6325 = (uint8_t*)a0_t6324 + 8ULL;
uint32_t a0_t6325;
__builtin_memcpy(&a0_t6325,a0_p6325,sizeof(a0_t6325));
double a0_t6326 = (double)a0_t6325;
double a0_t6327 = a0_t6323/a0_t6326;
double a0_t6328 = (double)(1.0);
double a0_t6329 = a0_t6327-a0_t6328;
double a0_v6330 = a0_t6329;
double a0_t6331 = (double)(2.0);
int32_t a0_t6332 = a0_v6298;
double a0_t6333 = (double)a0_t6332;
double a0_t6334 = a0_t6331*a0_t6333;
a0_s6259* a0_t6335 = a0_v6296;
void *a0_p6336 = (uint8_t*)a0_t6335 + 8ULL;
uint32_t a0_t6336;
__builtin_memcpy(&a0_t6336,a0_p6336,sizeof(a0_t6336));
double a0_t6337 = (double)a0_t6336;
double a0_t6338 = a0_t6334/a0_t6337;
double a0_t6339 = (double)(1.0);
double a0_t6340 = a0_t6338-a0_t6339;
double a0_v6341 = a0_t6340;
double a0_t6344 = (double)(0.94);
double a0_t6345 = a0_v6330;
double a0_t6346 = a0_v6330;
double a0_t6347 = a0_t6345*a0_t6346;
double a0_t6348 = a0_t6344-a0_t6347;
double a0_t6349 = a0_v6341;
double a0_t6350 = a0_v6341;
double a0_t6351 = a0_t6349*a0_t6350;
double a0_t6352 = a0_t6348-a0_t6351;
double a0_t6353 = (double)(0.53);
double a0_t6354 = a0_t6352/a0_t6353;
double a0_t6343 = a0_f4734(a0_t6354);
double a0_v6355 = a0_t6343;
double a0_t6358 = a0_v6330;
double a0_t6359 = a0_v6330;
double a0_t6360 = a0_t6358*a0_t6359;
double a0_t6361 = (double)(4.9);
double a0_t6362 = a0_t6360*a0_t6361;
double a0_t6363 = a0_v6341;
double a0_t6364 = (double)(0.406);
double a0_t6365 = a0_t6363-a0_t6364;
double a0_t6366 = a0_v6341;
double a0_t6367 = (double)(0.406);
double a0_t6368 = a0_t6366-a0_t6367;
double a0_t6369 = a0_t6365*a0_t6368;
double a0_t6370 = (double)(34.0);
double a0_t6371 = a0_t6369*a0_t6370;
double a0_t6372 = a0_t6362+a0_t6371;
double a0_t6373 = (double)(0.22);
double a0_t6374 = a0_t6372-a0_t6373;
double a0_t6375 = (double)(0.94);
double a0_t6376 = a0_t6374/a0_t6375;
double a0_t6357 = a0_f4734(a0_t6376);
double a0_v6377 = a0_t6357;
double a0_t6378 = a0_v6300;
double a0_t6379 = a0_v6355;
double a0_t6380 = a0_t6378*a0_t6379;
double a0_t6381 = (double)(0.045);
double a0_t6382 = (double)(0.955);
double a0_t6383 = a0_v6377;
double a0_t6384 = a0_t6382*a0_t6383;
double a0_t6385 = a0_t6381+a0_t6384;
double a0_t6386 = a0_t6380*a0_t6385;
double a0_v6387 = a0_t6386;
double a0_t6388 = a0_v6387;
double a0_t6389 = (double)(0.5);
bool a0_t6390 = a0_t6388<a0_t6389;
if (a0_t6390) {
return;
}
a0_s6259* a0_t6394 = a0_v6296;
void *a0_p6395 = (uint8_t*)a0_t6394 + 0ULL;
uint8_t* a0_t6395;
__builtin_memcpy(&a0_t6395,a0_p6395,sizeof(a0_t6395));
uint32_t a0_t6396 = (uint32_t)(4ULL);
int32_t a0_t6397 = a0_v6298;
uint32_t a0_t6398 = (uint32_t)a0_t6397;
a0_s6259* a0_t6399 = a0_v6296;
void *a0_p6400 = (uint8_t*)a0_t6399 + 8ULL;
uint32_t a0_t6400;
__builtin_memcpy(&a0_t6400,a0_p6400,sizeof(a0_t6400));
uint32_t a0_t6401 = (uint32_t)((uint64_t)a0_t6398*(uint64_t)a0_t6400);
int32_t a0_t6402 = a0_v6297;
uint32_t a0_t6403 = (uint32_t)a0_t6402;
uint32_t a0_t6404 = (uint32_t)((uint64_t)a0_t6401+(uint64_t)a0_t6403);
uint32_t a0_t6405 = (uint32_t)((uint64_t)a0_t6396*(uint64_t)a0_t6404);
uint8_t* a0_t6406 = a0_t6395+a0_t6405;
uint8_t* a0_v6407 = a0_t6406;
uint8_t* a0_t6408 = a0_v6407;
int64_t a0_t6409 = (int64_t)(0ULL);
void *a0_p6410 = (uint8_t*)a0_t6408 + (intptr_t)a0_t6409 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6413 = a0_v6407;
int64_t a0_t6414 = (int64_t)(0ULL);
void *a0_p6415 = (uint8_t*)a0_t6413 + (intptr_t)a0_t6414 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6415;
__builtin_memcpy(&a0_t6415,a0_p6415,sizeof(a0_t6415));
double a0_t6416 = a0_v6387;
a0_s6265 a0_t6417 = a0_v6299;
double a0_t6418 = a0_t6417.a0_m6269;
double a0_t6419 = a0_t6416*a0_t6418;
double a0_t6420 = (double)(0.5);
double a0_t6421 = a0_t6419+a0_t6420;
uint32_t a0_t6422 = (uint32_t)a0_ftou(a0_t6421,32);
uint8_t a0_t6412 = a0_f6275(a0_t6415,a0_t6422);
__builtin_memcpy(a0_p6410,&a0_t6412,sizeof(a0_t6412));
uint8_t* a0_t6424 = a0_v6407;
int64_t a0_t6425 = (int64_t)(1ULL);
void *a0_p6426 = (uint8_t*)a0_t6424 + (intptr_t)a0_t6425 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6429 = a0_v6407;
int64_t a0_t6430 = (int64_t)(1ULL);
void *a0_p6431 = (uint8_t*)a0_t6429 + (intptr_t)a0_t6430 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6431;
__builtin_memcpy(&a0_t6431,a0_p6431,sizeof(a0_t6431));
double a0_t6432 = a0_v6387;
a0_s6265 a0_t6433 = a0_v6299;
double a0_t6434 = a0_t6433.a0_m6268;
double a0_t6435 = a0_t6432*a0_t6434;
double a0_t6436 = (double)(0.5);
double a0_t6437 = a0_t6435+a0_t6436;
uint32_t a0_t6438 = (uint32_t)a0_ftou(a0_t6437,32);
uint8_t a0_t6428 = a0_f6275(a0_t6431,a0_t6438);
__builtin_memcpy(a0_p6426,&a0_t6428,sizeof(a0_t6428));
uint8_t* a0_t6440 = a0_v6407;
int64_t a0_t6441 = (int64_t)(2ULL);
void *a0_p6442 = (uint8_t*)a0_t6440 + (intptr_t)a0_t6441 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6445 = a0_v6407;
int64_t a0_t6446 = (int64_t)(2ULL);
void *a0_p6447 = (uint8_t*)a0_t6445 + (intptr_t)a0_t6446 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6447;
__builtin_memcpy(&a0_t6447,a0_p6447,sizeof(a0_t6447));
double a0_t6448 = a0_v6387;
a0_s6265 a0_t6449 = a0_v6299;
double a0_t6450 = a0_t6449.a0_m6267;
double a0_t6451 = a0_t6448*a0_t6450;
double a0_t6452 = (double)(0.5);
double a0_t6453 = a0_t6451+a0_t6452;
uint32_t a0_t6454 = (uint32_t)a0_ftou(a0_t6453,32);
uint8_t a0_t6444 = a0_f6275(a0_t6447,a0_t6454);
__builtin_memcpy(a0_p6442,&a0_t6444,sizeof(a0_t6444));
uint8_t* a0_t6456 = a0_v6407;
int64_t a0_t6457 = (int64_t)(3ULL);
void *a0_p6458 = (uint8_t*)a0_t6456 + (intptr_t)a0_t6457 * (intptr_t)sizeof(uint8_t);
uint8_t* a0_t6461 = a0_v6407;
int64_t a0_t6462 = (int64_t)(3ULL);
void *a0_p6463 = (uint8_t*)a0_t6461 + (intptr_t)a0_t6462 * (intptr_t)sizeof(uint8_t);
uint8_t a0_t6463;
__builtin_memcpy(&a0_t6463,a0_p6463,sizeof(a0_t6463));
double a0_t6464 = a0_v6387;
double a0_t6465 = (double)(0.5);
double a0_t6466 = a0_t6464+a0_t6465;
uint32_t a0_t6467 = (uint32_t)a0_ftou(a0_t6466,32);
uint8_t a0_t6460 = a0_f6275(a0_t6463,a0_t6467);
__builtin_memcpy(a0_p6458,&a0_t6460,sizeof(a0_t6460));
}
static a0_s6265 a0_f6469(uint32_t a0_v6470) {
uint32_t a0_t6472 = a0_v6470;
uint32_t a0_t6473 = (uint32_t)(6ULL);
uint32_t a0_t6474 = (uint32_t)a0_udiv(a0_t6472,a0_t6473,32,1);
uint32_t a0_v6475 = a0_t6474;
uint32_t a0_t6476 = a0_v6475;
uint32_t a0_t6477 = (uint32_t)(0ULL);
bool a0_t6478 = a0_t6476==a0_t6477;
if (a0_t6478) {
double a0_t6482 = (double)(0.12);
double a0_t6484 = (double)(0.44);
double a0_t6486 = (double)(1.0);
a0_s6265 a0_t6480;
a0_t6480.a0_m6267 = a0_t6482;
a0_t6480.a0_m6268 = a0_t6484;
a0_t6480.a0_m6269 = a0_t6486;
return a0_t6480;
}
uint32_t a0_t6489 = a0_v6475;
uint32_t a0_t6490 = (uint32_t)(1ULL);
bool a0_t6491 = a0_t6489==a0_t6490;
if (a0_t6491) {
double a0_t6495 = (double)(0.45);
double a0_t6497 = (double)(0.84);
double a0_t6499 = (double)(1.0);
a0_s6265 a0_t6493;
a0_t6493.a0_m6267 = a0_t6495;
a0_t6493.a0_m6268 = a0_t6497;
a0_t6493.a0_m6269 = a0_t6499;
return a0_t6493;
}
uint32_t a0_t6502 = a0_v6475;
uint32_t a0_t6503 = (uint32_t)(2ULL);
bool a0_t6504 = a0_t6502==a0_t6503;
if (a0_t6504) {
double a0_t6508 = (double)(0.46);
double a0_t6510 = (double)(0.55);
double a0_t6512 = (double)(1.0);
a0_s6265 a0_t6506;
a0_t6506.a0_m6267 = a0_t6508;
a0_t6506.a0_m6268 = a0_t6510;
a0_t6506.a0_m6269 = a0_t6512;
return a0_t6506;
}
uint32_t a0_t6515 = a0_v6475;
uint32_t a0_t6516 = (uint32_t)(3ULL);
bool a0_t6517 = a0_t6515==a0_t6516;
if (a0_t6517) {
double a0_t6521 = (double)(0.28);
double a0_t6523 = (double)(0.73);
double a0_t6525 = (double)(1.0);
a0_s6265 a0_t6519;
a0_t6519.a0_m6267 = a0_t6521;
a0_t6519.a0_m6268 = a0_t6523;
a0_t6519.a0_m6269 = a0_t6525;
return a0_t6519;
}
uint32_t a0_t6528 = a0_v6475;
uint32_t a0_t6529 = (uint32_t)(4ULL);
bool a0_t6530 = a0_t6528==a0_t6529;
if (a0_t6530) {
double a0_t6534 = (double)(0.86);
double a0_t6536 = (double)(0.95);
double a0_t6538 = (double)(1.0);
a0_s6265 a0_t6532;
a0_t6532.a0_m6267 = a0_t6534;
a0_t6532.a0_m6268 = a0_t6536;
a0_t6532.a0_m6269 = a0_t6538;
return a0_t6532;
}
double a0_t6543 = (double)(0.18);
double a0_t6545 = (double)(0.34);
double a0_t6547 = (double)(0.92);
a0_s6265 a0_t6541;
a0_t6541.a0_m6267 = a0_t6543;
a0_t6541.a0_m6268 = a0_t6545;
a0_t6541.a0_m6269 = a0_t6547;
return a0_t6541;
}
static a0_s6270 a0_f6549(a0_s6259* a0_v6550,float* a0_v6551) {
a0_s6259* a0_t6553 = a0_v6550;
void *a0_p6554 = (uint8_t*)a0_t6553 + 8ULL;
uint32_t a0_t6554;
__builtin_memcpy(&a0_t6554,a0_p6554,sizeof(a0_t6554));
double a0_t6555 = (double)a0_t6554;
double a0_v6556 = a0_t6555;
double a0_t6559 = a0_v6556;
double a0_t6560 = (double)(0.5);
double a0_t6561 = a0_t6559*a0_t6560;
a0_s6259* a0_t6562 = a0_v6550;
void *a0_p6563 = (uint8_t*)a0_t6562 + 16ULL;
double a0_t6563;
__builtin_memcpy(&a0_t6563,a0_p6563,sizeof(a0_t6563));
float* a0_t6564 = a0_v6551;
int64_t a0_t6565 = (int64_t)(0ULL);
void *a0_p6566 = (uint8_t*)a0_t6564 + (intptr_t)a0_t6565 * (intptr_t)sizeof(float);
float a0_t6566;
__builtin_memcpy(&a0_t6566,a0_p6566,sizeof(a0_t6566));
double a0_t6567 = (double)a0_t6566;
double a0_t6568 = a0_t6563*a0_t6567;
double a0_t6569 = a0_t6561+a0_t6568;
double a0_t6571 = a0_v6556;
double a0_t6572 = (double)(0.414);
double a0_t6573 = a0_t6571*a0_t6572;
a0_s6259* a0_t6574 = a0_v6550;
void *a0_p6575 = (uint8_t*)a0_t6574 + 16ULL;
double a0_t6575;
__builtin_memcpy(&a0_t6575,a0_p6575,sizeof(a0_t6575));
float* a0_t6576 = a0_v6551;
int64_t a0_t6577 = (int64_t)(1ULL);
void *a0_p6578 = (uint8_t*)a0_t6576 + (intptr_t)a0_t6577 * (intptr_t)sizeof(float);
float a0_t6578;
__builtin_memcpy(&a0_t6578,a0_p6578,sizeof(a0_t6578));
double a0_t6579 = (double)a0_t6578;
double a0_t6580 = a0_t6575*a0_t6579;
double a0_t6581 = a0_t6573+a0_t6580;
float* a0_t6583 = a0_v6551;
int64_t a0_t6584 = (int64_t)(2ULL);
void *a0_p6585 = (uint8_t*)a0_t6583 + (intptr_t)a0_t6584 * (intptr_t)sizeof(float);
float a0_t6585;
__builtin_memcpy(&a0_t6585,a0_p6585,sizeof(a0_t6585));
double a0_t6586 = (double)a0_t6585;
a0_s6270 a0_t6557;
a0_t6557.a0_m6272 = a0_t6569;
a0_t6557.a0_m6273 = a0_t6581;
a0_t6557.a0_m6274 = a0_t6586;
return a0_t6557;
}
static a0_s6270 a0_f6588(a0_s6270 a0_v6589,a0_s6270 a0_v6590,double a0_v6591) {
a0_s6270 a0_t6595 = a0_v6589;
double a0_t6596 = a0_t6595.a0_m6272;
double a0_t6597 = a0_v6591;
a0_s6270 a0_t6598 = a0_v6590;
double a0_t6599 = a0_t6598.a0_m6272;
a0_s6270 a0_t6600 = a0_v6589;
double a0_t6601 = a0_t6600.a0_m6272;
double a0_t6602 = a0_t6599-a0_t6601;
double a0_t6603 = a0_t6597*a0_t6602;
double a0_t6604 = a0_t6596+a0_t6603;
a0_s6270 a0_t6606 = a0_v6589;
double a0_t6607 = a0_t6606.a0_m6273;
double a0_t6608 = a0_v6591;
a0_s6270 a0_t6609 = a0_v6590;
double a0_t6610 = a0_t6609.a0_m6273;
a0_s6270 a0_t6611 = a0_v6589;
double a0_t6612 = a0_t6611.a0_m6273;
double a0_t6613 = a0_t6610-a0_t6612;
double a0_t6614 = a0_t6608*a0_t6613;
double a0_t6615 = a0_t6607+a0_t6614;
a0_s6270 a0_t6617 = a0_v6589;
double a0_t6618 = a0_t6617.a0_m6274;
a0_s6270 a0_t6619 = a0_v6590;
double a0_t6620 = a0_t6619.a0_m6274;
a0_s6270 a0_t6621 = a0_v6589;
double a0_t6622 = a0_t6621.a0_m6274;
double a0_t6623 = a0_t6620-a0_t6622;
double a0_t6624 = a0_v6591;
double a0_t6625 = a0_t6623*a0_t6624;
double a0_t6626 = a0_t6618+a0_t6625;
a0_s6270 a0_t6593;
a0_t6593.a0_m6272 = a0_t6604;
a0_t6593.a0_m6273 = a0_t6615;
a0_t6593.a0_m6274 = a0_t6626;
return a0_t6593;
}
static void a0_f6628(a0_s6259* a0_v6629,a0_s6270 a0_v6630,a0_s6270 a0_v6631,a0_s6265 a0_v6632,double a0_v6633) {
a0_s6259* a0_t6635 = a0_v6629;
void *a0_p6636 = (uint8_t*)a0_t6635 + 8ULL;
uint32_t a0_t6636;
__builtin_memcpy(&a0_t6636,a0_p6636,sizeof(a0_t6636));
double a0_t6637 = (double)a0_t6636;
double a0_v6638 = a0_t6637;
a0_s6270 a0_t6639 = a0_v6630;
double a0_t6640 = a0_t6639.a0_m6272;
double a0_t6641 = (double)(2.0);
double a0_t6642 = -a0_t6641;
bool a0_t6643 = a0_t6640<a0_t6642;
bool a0_t6649 = a0_t6643;
if (a0_t6649) {
a0_s6270 a0_t6644 = a0_v6631;
double a0_t6645 = a0_t6644.a0_m6272;
double a0_t6646 = (double)(2.0);
double a0_t6647 = -a0_t6646;
bool a0_t6648 = a0_t6645<a0_t6647;
a0_t6649 = a0_t6648;
}
bool a0_t6661 = a0_t6649;
if (!a0_t6661) {
a0_s6270 a0_t6650 = a0_v6630;
double a0_t6651 = a0_t6650.a0_m6273;
double a0_t6652 = (double)(2.0);
double a0_t6653 = -a0_t6652;
bool a0_t6654 = a0_t6651<a0_t6653;
bool a0_t6660 = a0_t6654;
if (a0_t6660) {
a0_s6270 a0_t6655 = a0_v6631;
double a0_t6656 = a0_t6655.a0_m6273;
double a0_t6657 = (double)(2.0);
double a0_t6658 = -a0_t6657;
bool a0_t6659 = a0_t6656<a0_t6658;
a0_t6660 = a0_t6659;
}
a0_t6661 = a0_t6660;
}
bool a0_t6671 = a0_t6661;
if (!a0_t6671) {
a0_s6270 a0_t6662 = a0_v6630;
double a0_t6663 = a0_t6662.a0_m6272;
double a0_t6664 = a0_v6638;
bool a0_t6665 = a0_t6663>a0_t6664;
bool a0_t6670 = a0_t6665;
if (a0_t6670) {
a0_s6270 a0_t6666 = a0_v6631;
double a0_t6667 = a0_t6666.a0_m6272;
double a0_t6668 = a0_v6638;
bool a0_t6669 = a0_t6667>a0_t6668;
a0_t6670 = a0_t6669;
}
a0_t6671 = a0_t6670;
}
bool a0_t6681 = a0_t6671;
if (!a0_t6681) {
a0_s6270 a0_t6672 = a0_v6630;
double a0_t6673 = a0_t6672.a0_m6273;
double a0_t6674 = a0_v6638;
bool a0_t6675 = a0_t6673>a0_t6674;
bool a0_t6680 = a0_t6675;
if (a0_t6680) {
a0_s6270 a0_t6676 = a0_v6631;
double a0_t6677 = a0_t6676.a0_m6273;
double a0_t6678 = a0_v6638;
bool a0_t6679 = a0_t6677>a0_t6678;
a0_t6680 = a0_t6679;
}
a0_t6681 = a0_t6680;
}
if (a0_t6681) {
return;
}
a0_s6270 a0_t6685 = a0_v6631;
double a0_t6686 = a0_t6685.a0_m6272;
a0_s6270 a0_t6687 = a0_v6630;
double a0_t6688 = a0_t6687.a0_m6272;
double a0_t6689 = a0_t6686-a0_t6688;
double a0_v6690 = a0_t6689;
a0_s6270 a0_t6691 = a0_v6631;
double a0_t6692 = a0_t6691.a0_m6273;
a0_s6270 a0_t6693 = a0_v6630;
double a0_t6694 = a0_t6693.a0_m6273;
double a0_t6695 = a0_t6692-a0_t6694;
double a0_v6696 = a0_t6695;
double a0_t6699 = a0_v6690;
double a0_t6700 = a0_v6690;
double a0_t6701 = a0_t6699*a0_t6700;
double a0_t6702 = a0_v6696;
double a0_t6703 = a0_v6696;
double a0_t6704 = a0_t6702*a0_t6703;
double a0_t6705 = a0_t6701+a0_t6704;
double a0_t6698 = sqrt(a0_t6705);
double a0_v6706 = a0_t6698;
double a0_t6707 = a0_v6706;
uint32_t a0_t6708 = (uint32_t)a0_ftou(a0_t6707,32);
uint32_t a0_t6709 = (uint32_t)(1ULL);
uint32_t a0_t6710 = (uint32_t)((uint64_t)a0_t6708+(uint64_t)a0_t6709);
uint32_t a0_v6711 = a0_t6710;
double a0_t6712 = a0_v6633;
double a0_t6713 = a0_v6706;
double a0_t6714 = a0_t6712*a0_t6713;
uint32_t a0_t6715 = a0_v6711;
double a0_t6716 = (double)a0_t6715;
double a0_t6717 = a0_t6714/a0_t6716;
a0_s6259* a0_t6718 = a0_v6629;
void *a0_p6719 = (uint8_t*)a0_t6718 + 24ULL;
double a0_t6719;
__builtin_memcpy(&a0_t6719,a0_p6719,sizeof(a0_t6719));
double a0_t6720 = a0_t6717*a0_t6719;
double a0_v6721 = a0_t6720;
uint32_t a0_t6722 = (uint32_t)(0ULL);
uint32_t a0_v6723 = a0_t6722;
while (true) {
uint32_t a0_t6724 = a0_v6723;
uint32_t a0_t6725 = a0_v6711;
bool a0_t6726 = a0_t6724<a0_t6725;
if (!a0_t6726) break;
{
uint32_t a0_t6728 = a0_v6723;
double a0_t6729 = (double)a0_t6728;
double a0_t6730 = (double)(0.5);
double a0_t6731 = a0_t6729+a0_t6730;
uint32_t a0_t6732 = a0_v6711;
double a0_t6733 = (double)a0_t6732;
double a0_t6734 = a0_t6731/a0_t6733;
double a0_v6735 = a0_t6734;
a0_s6270 a0_t6738 = a0_v6630;
a0_s6270 a0_t6739 = a0_v6631;
double a0_t6740 = a0_v6735;
a0_s6270 a0_t6737 = a0_f6588(a0_t6738,a0_t6739,a0_t6740);
a0_s6270 a0_v6741 = a0_t6737;
a0_s6270 a0_t6742 = a0_v6741;
double a0_t6743 = a0_t6742.a0_m6272;
double a0_t6744 = (double)(0.0);
bool a0_t6745 = a0_t6743>=a0_t6744;
bool a0_t6750 = a0_t6745;
if (a0_t6750) {
a0_s6270 a0_t6746 = a0_v6741;
double a0_t6747 = a0_t6746.a0_m6273;
double a0_t6748 = (double)(0.0);
bool a0_t6749 = a0_t6747>=a0_t6748;
a0_t6750 = a0_t6749;
}
bool a0_t6755 = a0_t6750;
if (a0_t6755) {
a0_s6270 a0_t6751 = a0_v6741;
double a0_t6752 = a0_t6751.a0_m6272;
double a0_t6753 = a0_v6638;
bool a0_t6754 = a0_t6752<a0_t6753;
a0_t6755 = a0_t6754;
}
bool a0_t6760 = a0_t6755;
if (a0_t6760) {
a0_s6270 a0_t6756 = a0_v6741;
double a0_t6757 = a0_t6756.a0_m6273;
double a0_t6758 = a0_v6638;
bool a0_t6759 = a0_t6757<a0_t6758;
a0_t6760 = a0_t6759;
}
if (a0_t6760) {
a0_s6270 a0_t6762 = a0_v6741;
double a0_t6763 = a0_t6762.a0_m6272;
int32_t a0_t6764 = (int32_t)a0_ftos(a0_t6763,32);
int32_t a0_v6765 = a0_t6764;
a0_s6270 a0_t6766 = a0_v6741;
double a0_t6767 = a0_t6766.a0_m6273;
int32_t a0_t6768 = (int32_t)a0_ftos(a0_t6767,32);
int32_t a0_v6769 = a0_t6768;
a0_s6270 a0_t6770 = a0_v6741;
double a0_t6771 = a0_t6770.a0_m6272;
int32_t a0_t6772 = a0_v6765;
double a0_t6773 = (double)a0_t6772;
double a0_t6774 = a0_t6771-a0_t6773;
double a0_v6775 = a0_t6774;
a0_s6270 a0_t6776 = a0_v6741;
double a0_t6777 = a0_t6776.a0_m6273;
int32_t a0_t6778 = a0_v6769;
double a0_t6779 = (double)a0_t6778;
double a0_t6780 = a0_t6777-a0_t6779;
double a0_v6781 = a0_t6780;
double a0_t6782 = a0_v6721;
a0_s6270 a0_t6783 = a0_v6741;
double a0_t6784 = a0_t6783.a0_m6274;
double a0_t6785 = a0_t6782*a0_t6784;
double a0_v6786 = a0_t6785;
a0_s6259* a0_t6789 = a0_v6629;
int32_t a0_t6790 = a0_v6765;
int32_t a0_t6791 = a0_v6769;
a0_s6265 a0_t6792 = a0_v6632;
double a0_t6793 = a0_v6786;
double a0_t6794 = (double)(1.0);
double a0_t6795 = a0_v6775;
double a0_t6796 = a0_t6794-a0_t6795;
double a0_t6797 = a0_t6793*a0_t6796;
double a0_t6798 = (double)(1.0);
double a0_t6799 = a0_v6781;
double a0_t6800 = a0_t6798-a0_t6799;
double a0_t6801 = a0_t6797*a0_t6800;
a0_f6294(a0_t6789,a0_t6790,a0_t6791,a0_t6792,a0_t6801);
a0_unit a0_t6788 = {};
a0_s6259* a0_t6805 = a0_v6629;
int32_t a0_t6806 = a0_v6765;
int32_t a0_t6807 = (int32_t)(1ULL);
int32_t a0_t6808 = (int32_t)((uint64_t)a0_t6806+(uint64_t)a0_t6807);
int32_t a0_t6809 = a0_v6769;
a0_s6265 a0_t6810 = a0_v6632;
double a0_t6811 = a0_v6786;
double a0_t6812 = a0_v6775;
double a0_t6813 = a0_t6811*a0_t6812;
double a0_t6814 = (double)(1.0);
double a0_t6815 = a0_v6781;
double a0_t6816 = a0_t6814-a0_t6815;
double a0_t6817 = a0_t6813*a0_t6816;
a0_f6294(a0_t6805,a0_t6808,a0_t6809,a0_t6810,a0_t6817);
a0_unit a0_t6804 = {};
a0_s6259* a0_t6821 = a0_v6629;
int32_t a0_t6822 = a0_v6765;
int32_t a0_t6823 = a0_v6769;
int32_t a0_t6824 = (int32_t)(1ULL);
int32_t a0_t6825 = (int32_t)((uint64_t)a0_t6823+(uint64_t)a0_t6824);
a0_s6265 a0_t6826 = a0_v6632;
double a0_t6827 = a0_v6786;
double a0_t6828 = (double)(1.0);
double a0_t6829 = a0_v6775;
double a0_t6830 = a0_t6828-a0_t6829;
double a0_t6831 = a0_t6827*a0_t6830;
double a0_t6832 = a0_v6781;
double a0_t6833 = a0_t6831*a0_t6832;
a0_f6294(a0_t6821,a0_t6822,a0_t6825,a0_t6826,a0_t6833);
a0_unit a0_t6820 = {};
a0_s6259* a0_t6837 = a0_v6629;
int32_t a0_t6838 = a0_v6765;
int32_t a0_t6839 = (int32_t)(1ULL);
int32_t a0_t6840 = (int32_t)((uint64_t)a0_t6838+(uint64_t)a0_t6839);
int32_t a0_t6841 = a0_v6769;
int32_t a0_t6842 = (int32_t)(1ULL);
int32_t a0_t6843 = (int32_t)((uint64_t)a0_t6841+(uint64_t)a0_t6842);
a0_s6265 a0_t6844 = a0_v6632;
double a0_t6845 = a0_v6786;
double a0_t6846 = a0_v6775;
double a0_t6847 = a0_t6845*a0_t6846;
double a0_t6848 = a0_v6781;
double a0_t6849 = a0_t6847*a0_t6848;
a0_f6294(a0_t6837,a0_t6840,a0_t6843,a0_t6844,a0_t6849);
a0_unit a0_t6836 = {};
}
void *a0_p6852 = (void*)&a0_v6723;
uint32_t a0_t6852;
__builtin_memcpy(&a0_t6852,a0_p6852,sizeof(a0_t6852));
uint32_t a0_t6853 = (uint32_t)(1ULL);
uint32_t a0_t6854 = (uint32_t)((uint64_t)a0_t6852+(uint64_t)a0_t6853);
__builtin_memcpy(a0_p6852,&a0_t6854,sizeof(a0_t6854));
}
}
}
static void a0_f6856(a0_s6259* a0_v6857,a0_s6270 a0_v6858,double a0_v6859) {
a0_s6259* a0_t6861 = a0_v6857;
void *a0_p6862 = (uint8_t*)a0_t6861 + 24ULL;
double a0_t6862;
__builtin_memcpy(&a0_t6862,a0_p6862,sizeof(a0_t6862));
double a0_t6863 = (double)(23.0);
double a0_t6864 = a0_t6862*a0_t6863;
double a0_v6865 = a0_t6864;
double a0_t6866 = a0_v6865;
int32_t a0_t6867 = (int32_t)a0_ftos(a0_t6866,32);
int32_t a0_t6868 = (int32_t)(1ULL);
int32_t a0_t6869 = (int32_t)((uint64_t)a0_t6867+(uint64_t)a0_t6868);
int32_t a0_v6870 = a0_t6869;
int32_t a0_t6871 = a0_v6870;
int32_t a0_t6872 = (int32_t)(0ULL-(uint64_t)a0_t6871);
int32_t a0_v6873 = a0_t6872;
double a0_t6876 = (double)(0.02);
double a0_t6878 = (double)(0.38);
double a0_t6880 = (double)(1.0);
a0_s6265 a0_t6874;
a0_t6874.a0_m6267 = a0_t6876;
a0_t6874.a0_m6268 = a0_t6878;
a0_t6874.a0_m6269 = a0_t6880;
a0_s6265 a0_v6881 = a0_t6874;
double a0_t6884 = (double)(0.92);
double a0_t6886 = (double)(1.0);
double a0_t6888 = (double)(1.0);
a0_s6265 a0_t6882;
a0_t6882.a0_m6267 = a0_t6884;
a0_t6882.a0_m6268 = a0_t6886;
a0_t6882.a0_m6269 = a0_t6888;
a0_s6265 a0_v6889 = a0_t6882;
while (true) {
int32_t a0_t6890 = a0_v6873;
int32_t a0_t6891 = a0_v6870;
bool a0_t6892 = a0_t6890<=a0_t6891;
if (!a0_t6892) break;
{
int32_t a0_t6894 = a0_v6870;
int32_t a0_t6895 = (int32_t)(0ULL-(uint64_t)a0_t6894);
int32_t a0_v6896 = a0_t6895;
while (true) {
int32_t a0_t6897 = a0_v6896;
int32_t a0_t6898 = a0_v6870;
bool a0_t6899 = a0_t6897<=a0_t6898;
if (!a0_t6899) break;
{
a0_s6270 a0_t6901 = a0_v6858;
double a0_t6902 = a0_t6901.a0_m6272;
int32_t a0_t6903 = (int32_t)a0_ftos(a0_t6902,32);
int32_t a0_t6904 = a0_v6896;
int32_t a0_t6905 = (int32_t)((uint64_t)a0_t6903+(uint64_t)a0_t6904);
int32_t a0_v6906 = a0_t6905;
a0_s6270 a0_t6907 = a0_v6858;
double a0_t6908 = a0_t6907.a0_m6273;
int32_t a0_t6909 = (int32_t)a0_ftos(a0_t6908,32);
int32_t a0_t6910 = a0_v6873;
int32_t a0_t6911 = (int32_t)((uint64_t)a0_t6909+(uint64_t)a0_t6910);
int32_t a0_v6912 = a0_t6911;
int32_t a0_t6913 = a0_v6906;
double a0_t6914 = (double)a0_t6913;
a0_s6270 a0_t6915 = a0_v6858;
double a0_t6916 = a0_t6915.a0_m6272;
double a0_t6917 = a0_t6914-a0_t6916;
double a0_v6918 = a0_t6917;
int32_t a0_t6919 = a0_v6912;
double a0_t6920 = (double)a0_t6919;
a0_s6270 a0_t6921 = a0_v6858;
double a0_t6922 = a0_t6921.a0_m6273;
double a0_t6923 = a0_t6920-a0_t6922;
double a0_v6924 = a0_t6923;
double a0_t6925 = a0_v6918;
double a0_t6926 = a0_v6918;
double a0_t6927 = a0_t6925*a0_t6926;
double a0_t6928 = a0_v6924;
double a0_t6929 = a0_v6924;
double a0_t6930 = a0_t6928*a0_t6929;
double a0_t6931 = a0_t6927+a0_t6930;
double a0_t6932 = a0_v6865;
double a0_t6933 = a0_v6865;
double a0_t6934 = a0_t6932*a0_t6933;
double a0_t6935 = a0_t6931/a0_t6934;
double a0_v6936 = a0_t6935;
double a0_t6937 = a0_v6936;
double a0_t6938 = (double)(1.0);
bool a0_t6939 = a0_t6937<a0_t6938;
if (a0_t6939) {
double a0_t6941 = (double)(1.0);
double a0_t6942 = a0_v6936;
double a0_t6943 = a0_t6941-a0_t6942;
double a0_t6944 = (double)(1.0);
double a0_t6945 = (double)(38.0);
double a0_t6946 = a0_v6936;
double a0_t6947 = a0_t6945*a0_t6946;
double a0_t6948 = a0_t6944+a0_t6947;
double a0_t6949 = a0_t6943/a0_t6948;
double a0_v6950 = a0_t6949;
a0_s6259* a0_t6953 = a0_v6857;
int32_t a0_t6954 = a0_v6906;
int32_t a0_t6955 = a0_v6912;
a0_s6265 a0_t6956 = a0_v6881;
double a0_t6957 = a0_v6859;
double a0_t6958 = (double)(260.0);
double a0_t6959 = a0_t6957*a0_t6958;
double a0_t6960 = a0_v6950;
double a0_t6961 = a0_t6959*a0_t6960;
a0_f6294(a0_t6953,a0_t6954,a0_t6955,a0_t6956,a0_t6961);
a0_unit a0_t6952 = {};
double a0_t6963 = a0_v6936;
double a0_t6964 = (double)(0.016);
bool a0_t6965 = a0_t6963<a0_t6964;
if (a0_t6965) {
a0_s6259* a0_t6969 = a0_v6857;
int32_t a0_t6970 = a0_v6906;
int32_t a0_t6971 = a0_v6912;
a0_s6265 a0_t6972 = a0_v6889;
double a0_t6973 = a0_v6859;
double a0_t6974 = (double)(340.0);
double a0_t6975 = a0_t6973*a0_t6974;
double a0_t6976 = (double)(1.0);
double a0_t6977 = a0_v6936;
double a0_t6978 = (double)(0.016);
double a0_t6979 = a0_t6977/a0_t6978;
double a0_t6980 = a0_t6976-a0_t6979;
double a0_t6981 = a0_t6975*a0_t6980;
a0_f6294(a0_t6969,a0_t6970,a0_t6971,a0_t6972,a0_t6981);
a0_unit a0_t6968 = {};
}
}
void *a0_p6985 = (void*)&a0_v6896;
int32_t a0_t6985;
__builtin_memcpy(&a0_t6985,a0_p6985,sizeof(a0_t6985));
int32_t a0_t6986 = (int32_t)(1ULL);
int32_t a0_t6987 = (int32_t)((uint64_t)a0_t6985+(uint64_t)a0_t6986);
__builtin_memcpy(a0_p6985,&a0_t6987,sizeof(a0_t6987));
}
}
void *a0_p6989 = (void*)&a0_v6873;
int32_t a0_t6989;
__builtin_memcpy(&a0_t6989,a0_p6989,sizeof(a0_t6989));
int32_t a0_t6990 = (int32_t)(1ULL);
int32_t a0_t6991 = (int32_t)((uint64_t)a0_t6989+(uint64_t)a0_t6990);
__builtin_memcpy(a0_p6989,&a0_t6991,sizeof(a0_t6991));
}
}
}
static void a0_f6993(a0_s6259* a0_v6994,float* a0_v6995,uint32_t a0_v6996,double a0_v6997,uint32_t a0_v6998) {
double a0_t7000 = a0_v6997;
double a0_t7001 = (double)(0.12);
double a0_t7002 = (double)(0.023);
uint32_t a0_t7003 = a0_v6998;
uint32_t a0_t7004 = (uint32_t)(7ULL);
uint32_t a0_t7005 = (uint32_t)a0_udiv(a0_t7003,a0_t7004,32,1);
double a0_t7006 = (double)a0_t7005;
double a0_t7007 = a0_t7002*a0_t7006;
double a0_t7008 = a0_t7001+a0_t7007;
double a0_t7009 = a0_t7000*a0_t7008;
uint32_t a0_t7010 = a0_v6998;
double a0_t7011 = (double)a0_t7010;
double a0_t7012 = (double)(0.618033989);
double a0_t7013 = a0_t7011*a0_t7012;
double a0_t7014 = a0_t7009+a0_t7013;
double a0_v7015 = a0_t7014;
double a0_t7016 = a0_v7015;
double a0_t7019 = a0_v7015;
double a0_t7018 = floor(a0_t7019);
double a0_t7020 = a0_t7016-a0_t7018;
uint32_t a0_t7021 = a0_v6996;
double a0_t7022 = (double)a0_t7021;
double a0_t7023 = a0_t7020*a0_t7022;
double a0_v7024 = a0_t7023;
double a0_t7025 = a0_v7024;
uint32_t a0_t7026 = (uint32_t)a0_ftou(a0_t7025,32);
uint32_t a0_v7027 = a0_t7026;
a0_s6259* a0_t7030 = a0_v6994;
float* a0_t7031 = a0_v6995;
uint32_t a0_t7032 = (uint32_t)(3ULL);
uint32_t a0_t7033 = a0_v7027;
uint32_t a0_t7034 = (uint32_t)((uint64_t)a0_t7032*(uint64_t)a0_t7033);
float* a0_t7035 = a0_t7031+a0_t7034;
a0_s6270 a0_t7029 = a0_f6549(a0_t7030,a0_t7035);
a0_s6270 a0_v7036 = a0_t7029;
a0_s6259* a0_t7039 = a0_v6994;
float* a0_t7040 = a0_v6995;
uint32_t a0_t7041 = (uint32_t)(3ULL);
uint32_t a0_t7042 = a0_v7027;
uint32_t a0_t7043 = (uint32_t)((uint64_t)a0_t7041*(uint64_t)a0_t7042);
float* a0_t7044 = a0_t7040+a0_t7043;
int64_t a0_t7045 = (int64_t)(3ULL);
float* a0_t7046 = a0_t7044+a0_t7045;
a0_s6270 a0_t7038 = a0_f6549(a0_t7039,a0_t7046);
a0_s6270 a0_v7047 = a0_t7038;
a0_s6270 a0_t7050 = a0_v7036;
a0_s6270 a0_t7051 = a0_v7047;
double a0_t7052 = a0_v7024;
uint32_t a0_t7053 = a0_v7027;
double a0_t7054 = (double)a0_t7053;
double a0_t7055 = a0_t7052-a0_t7054;
a0_s6270 a0_t7049 = a0_f6588(a0_t7050,a0_t7051,a0_t7055);
a0_s6270 a0_v7056 = a0_t7049;
a0_s6270 a0_t7057 = a0_v7056;
a0_s6270 a0_v7058 = a0_t7057;
uint32_t a0_t7059 = a0_v6996;
uint32_t a0_t7060 = (uint32_t)(7ULL);
uint32_t a0_t7061 = (uint32_t)a0_udiv(a0_t7059,a0_t7060,32,0);
uint32_t a0_v7062 = a0_t7061;
uint32_t a0_t7063 = (uint32_t)(0ULL);
uint32_t a0_v7064 = a0_t7063;
while (true) {
uint32_t a0_t7065 = a0_v7064;
uint32_t a0_t7066 = a0_v7062;
bool a0_t7067 = a0_t7065<a0_t7066;
if (!a0_t7067) break;
{
a0_s6259* a0_t7071 = a0_v6994;
float* a0_t7072 = a0_v6995;
uint32_t a0_t7073 = (uint32_t)(3ULL);
uint32_t a0_t7074 = a0_v7027;
uint32_t a0_t7075 = (uint32_t)((uint64_t)a0_t7073*(uint64_t)a0_t7074);
float* a0_t7076 = a0_t7072+a0_t7075;
a0_s6270 a0_t7070 = a0_f6549(a0_t7071,a0_t7076);
a0_s6270 a0_v7077 = a0_t7070;
a0_s6270 a0_t7078 = a0_v7077;
double a0_t7079 = a0_t7078.a0_m6272;
a0_s6270 a0_t7080 = a0_v7058;
double a0_t7081 = a0_t7080.a0_m6272;
double a0_t7082 = a0_t7079-a0_t7081;
double a0_v7083 = a0_t7082;
a0_s6270 a0_t7084 = a0_v7077;
double a0_t7085 = a0_t7084.a0_m6273;
a0_s6270 a0_t7086 = a0_v7058;
double a0_t7087 = a0_t7086.a0_m6273;
double a0_t7088 = a0_t7085-a0_t7087;
double a0_v7089 = a0_t7088;
double a0_t7090 = a0_v7083;
double a0_t7091 = a0_v7083;
double a0_t7092 = a0_t7090*a0_t7091;
double a0_t7093 = a0_v7089;
double a0_t7094 = a0_v7089;
double a0_t7095 = a0_t7093*a0_t7094;
double a0_t7096 = a0_t7092+a0_t7095;
double a0_t7097 = (double)(0.5);
a0_s6259* a0_t7098 = a0_v6994;
void *a0_p7099 = (uint8_t*)a0_t7098 + 16ULL;
double a0_t7099;
__builtin_memcpy(&a0_t7099,a0_p7099,sizeof(a0_t7099));
double a0_t7100 = a0_t7097*a0_t7099;
a0_s6259* a0_t7101 = a0_v6994;
void *a0_p7102 = (uint8_t*)a0_t7101 + 16ULL;
double a0_t7102;
__builtin_memcpy(&a0_t7102,a0_p7102,sizeof(a0_t7102));
double a0_t7103 = a0_t7100*a0_t7102;
bool a0_t7104 = a0_t7096>a0_t7103;
if (a0_t7104) {
break;
}
double a0_t7108 = (double)(1.0);
uint32_t a0_t7109 = a0_v7064;
double a0_t7110 = (double)a0_t7109;
uint32_t a0_t7111 = a0_v7062;
double a0_t7112 = (double)a0_t7111;
double a0_t7113 = a0_t7110/a0_t7112;
double a0_t7114 = a0_t7108-a0_t7113;
double a0_v7115 = a0_t7114;
a0_s6259* a0_t7118 = a0_v6994;
a0_s6270 a0_t7119 = a0_v7058;
a0_s6270 a0_t7120 = a0_v7077;
double a0_t7123 = (double)(0.04);
double a0_t7125 = (double)(0.38);
double a0_t7127 = (double)(1.0);
a0_s6265 a0_t7121;
a0_t7121.a0_m6267 = a0_t7123;
a0_t7121.a0_m6268 = a0_t7125;
a0_t7121.a0_m6269 = a0_t7127;
double a0_t7128 = (double)(430.0);
double a0_t7129 = a0_v7115;
double a0_t7130 = a0_t7128*a0_t7129;
a0_f6628(a0_t7118,a0_t7119,a0_t7120,a0_t7121,a0_t7130);
a0_unit a0_t7117 = {};
void *a0_p7132 = (void*)&a0_v7058;
a0_s6270 a0_t7133 = a0_v7077;
__builtin_memcpy(a0_p7132,&a0_t7133,sizeof(a0_t7133));
void *a0_p7135 = (void*)&a0_v7027;
uint32_t a0_t7136;
uint32_t a0_t7137 = a0_v7027;
uint32_t a0_t7138 = (uint32_t)(0ULL);
bool a0_t7139 = a0_t7137==a0_t7138;
if (a0_t7139) {
uint32_t a0_t7141 = a0_v6996;
uint32_t a0_t7142 = (uint32_t)(1ULL);
uint32_t a0_t7143 = (uint32_t)((uint64_t)a0_t7141-(uint64_t)a0_t7142);
a0_t7136 = a0_t7143;goto a0_yield7136;
}
else {
{
uint32_t a0_t7147 = a0_v7027;
uint32_t a0_t7148 = (uint32_t)(1ULL);
uint32_t a0_t7149 = (uint32_t)((uint64_t)a0_t7147-(uint64_t)a0_t7148);
a0_t7136 = a0_t7149;goto a0_yield7136;
}
}
a0_yield7136:;
__builtin_memcpy(a0_p7135,&a0_t7136,sizeof(a0_t7136));
void *a0_p7152 = (void*)&a0_v7064;
uint32_t a0_t7152;
__builtin_memcpy(&a0_t7152,a0_p7152,sizeof(a0_t7152));
uint32_t a0_t7153 = (uint32_t)(1ULL);
uint32_t a0_t7154 = (uint32_t)((uint64_t)a0_t7152+(uint64_t)a0_t7153);
__builtin_memcpy(a0_p7152,&a0_t7154,sizeof(a0_t7154));
}
}
a0_s6259* a0_t7158 = a0_v6994;
a0_s6270 a0_t7159 = a0_v7056;
a0_s6270 a0_t7162 = a0_v7056;
double a0_t7163 = a0_t7162.a0_m6274;
double a0_t7164 = (double)(1.8);
double a0_t7165 = a0_t7163*a0_t7164;
double a0_t7166 = (double)(0.0);
double a0_t7167 = (double)(1.0);
double a0_t7161 = a0_f4713(a0_t7165,a0_t7166,a0_t7167);
a0_f6856(a0_t7158,a0_t7159,a0_t7161);
a0_unit a0_t7157 = {};
}
static int32_t a0_f7169(uint8_t* a0_v7170,uint32_t a0_v7171,double a0_v7172,double a0_v7173,uint32_t a0_v7174) {
uint8_t* a0_t7176 = a0_v7170;
uint64_t a0_t7177 = (uint64_t)(0ULL);
uint8_t* a0_t7178 = (uint8_t*)(uintptr_t)a0_t7177;
bool a0_t7179 = a0_t7176==a0_t7178;
bool a0_t7183 = a0_t7179;
if (!a0_t7183) {
uint32_t a0_t7180 = a0_v7171;
uint32_t a0_t7181 = (uint32_t)(128ULL);
bool a0_t7182 = a0_t7180<a0_t7181;
a0_t7183 = a0_t7182;
}
bool a0_t7187 = a0_t7183;
if (!a0_t7187) {
uint32_t a0_t7184 = a0_v7171;
uint32_t a0_t7185 = (uint32_t)(1536ULL);
bool a0_t7186 = a0_t7184>a0_t7185;
a0_t7187 = a0_t7186;
}
if (a0_t7187) {
int32_t a0_t7189 = (int32_t)(1ULL);
return a0_t7189;
}
uint8_t* a0_t7194 = a0_v7170;
void* a0_t7195 = (void*)a0_t7194;
int32_t a0_t7196 = (int32_t)(0ULL);
uint32_t a0_t7197 = a0_v7171;
uint32_t a0_t7198 = a0_v7171;
uint32_t a0_t7199 = (uint32_t)((uint64_t)a0_t7197*(uint64_t)a0_t7198);
uint32_t a0_t7200 = (uint32_t)(4ULL);
uint32_t a0_t7201 = (uint32_t)((uint64_t)a0_t7199*(uint64_t)a0_t7200);
uint64_t a0_t7202 = (uint64_t)a0_t7201;
void* a0_t7193 = memset(a0_t7195,a0_t7196,a0_t7202);
a0_s4697 a0_t7204;
{
uint32_t a0_t7207 = a0_v7174;
double a0_t7208 = a0_v7172;
double a0_t7209 = (double)(0.0);
double a0_t7210 = (double)(0.0);
double a0_t7211 = (double)(0.0);
a0_s4792 a0_t7206 = a0_f5129(a0_t7207,a0_t7208,a0_t7209,a0_t7210,a0_t7211);
a0_s4792 a0_v8414 = a0_t7206;
a0_s4792 a0_t8429 = a0_v8414;
uint32_t a0_t8427 = a0_t8429.tag;
uint32_t a0_t8428 = (uint32_t)(0ULL);
bool a0_t8430 = a0_t8427==a0_t8428;
if (a0_t8430) {
a0_s4792 a0_t8417 = a0_v8414;
a0_s4697 a0_t8416 = a0_t8417.payload.v0.a0_m7563;
a0_s4697 a0_v8418 = a0_t8416;
a0_s4697 a0_t7218 = a0_v8418;
a0_t7204 = a0_t7218;goto a0_yield7204;
}
{
a0_s4792 a0_t8421 = a0_v8414;
int32_t a0_t8420 = a0_t8421.payload.v1.a0_m7565;
int32_t a0_v8422 = a0_t8420;
{
int32_t a0_t7225 = a0_v8422;
return a0_t7225;
}
}
}
a0_yield7204:;
a0_s4697 a0_v7227 = a0_t7204;
double a0_t7231 = (double)(0.0);
a0_a7548 a0_t7230;
for(uint64_t a0_i7230=0;a0_i7230<12ULL;a0_i7230++){a0_t7230.data[a0_i7230]=a0_t7231;}
a0_a7548 a0_v7233 = a0_t7230;
void *a0_p7234 = (void*)&a0_v7233;
int64_t a0_t7235 = (int64_t)(10ULL);
if((uint64_t)a0_t7235>=12ULL)__builtin_trap();
void *a0_p7236 = (uint8_t*)a0_p7234 + (intptr_t)a0_t7235 * (intptr_t)sizeof(double);
double a0_t7237 = a0_v7172;
__builtin_memcpy(a0_p7236,&a0_t7237,sizeof(a0_t7237));
void *a0_p7239 = (void*)&a0_v7233;
int64_t a0_t7240 = (int64_t)(11ULL);
if((uint64_t)a0_t7240>=12ULL)__builtin_trap();
void *a0_p7241 = (uint8_t*)a0_p7239 + (intptr_t)a0_t7240 * (intptr_t)sizeof(double);
double a0_t7242 = a0_v7173;
__builtin_memcpy(a0_p7241,&a0_t7242,sizeof(a0_t7242));
float a0_t7247 = (float)(0.0);
a0_a7613 a0_t7246;
for(uint64_t a0_i7246=0;a0_i7246<18334ULL;a0_i7246++){a0_t7246.data[a0_i7246]=a0_t7247;}
a0_a7613 a0_v7249 = a0_t7246;
void *a0_p7250 = (void*)&a0_v7249;
int64_t a0_t7251 = (int64_t)(0ULL);
if((uint64_t)a0_t7251>=18334ULL)__builtin_trap();
void *a0_p7252 = (uint8_t*)a0_p7250 + (intptr_t)a0_t7251 * (intptr_t)sizeof(float);
float* a0_t7253 = a0_p7252;
float* a0_t7254 = (float*)a0_t7253;
float* a0_v7255 = a0_t7254;
uint32_t a0_t7256 = (uint32_t)(144ULL);
uint32_t a0_v7257 = a0_t7256;
uint32_t a0_t7258 = (uint32_t)(42ULL);
uint32_t a0_v7259 = a0_t7258;
float* a0_t7262 = a0_v7255;
void *a0_p7263 = (void*)&a0_v7227;
a0_s4697* a0_t7264 = a0_p7263;
a0_s4697* a0_t7265 = (a0_s4697*)a0_t7264;
void *a0_p7266 = (void*)&a0_v7233;
int64_t a0_t7267 = (int64_t)(0ULL);
if((uint64_t)a0_t7267>=12ULL)__builtin_trap();
void *a0_p7268 = (uint8_t*)a0_p7266 + (intptr_t)a0_t7267 * (intptr_t)sizeof(double);
double* a0_t7269 = a0_p7268;
double* a0_t7270 = (double*)a0_t7269;
uint32_t a0_t7271 = a0_v7257;
uint32_t a0_t7272 = a0_v7259;
a0_f5941(a0_t7262,a0_t7265,a0_t7270,a0_t7271,a0_t7272);
a0_unit a0_t7261 = {};
uint32_t a0_t7274 = a0_v7171;
double a0_t7275 = (double)a0_t7274;
double a0_v7276 = a0_t7275;
uint8_t* a0_t7279 = a0_v7170;
uint32_t a0_t7281 = a0_v7171;
double a0_t7283 = a0_v7276;
double a0_t7284 = (double)(0.220);
double a0_t7285 = a0_t7283*a0_t7284;
double a0_t7287 = a0_v7276;
double a0_t7288 = (double)(560.0);
double a0_t7289 = a0_t7287/a0_t7288;
a0_s6259 a0_t7277;
a0_t7277.a0_m6261 = a0_t7279;
a0_t7277.a0_m6262 = a0_t7281;
a0_t7277.a0_m6263 = a0_t7285;
a0_t7277.a0_m6264 = a0_t7289;
a0_s6259 a0_v7290 = a0_t7277;
void *a0_p7291 = (void*)&a0_v7290;
a0_s6259* a0_t7292 = a0_p7291;
a0_s6259* a0_t7293 = (a0_s6259*)a0_t7292;
a0_s6259* a0_v7294 = a0_t7293;
uint32_t a0_t7295 = (uint32_t)(0ULL);
uint32_t a0_v7296 = a0_t7295;
while (true) {
uint32_t a0_t7297 = a0_v7296;
uint32_t a0_t7298 = a0_v7259;
bool a0_t7299 = a0_t7297<a0_t7298;
if (!a0_t7299) break;
{
float* a0_t7301 = a0_v7255;
int64_t a0_t7302 = (int64_t)(64ULL);
float* a0_t7303 = a0_t7301+a0_t7302;
uint32_t a0_t7304 = (uint32_t)(3ULL);
uint32_t a0_t7305 = a0_v7257;
uint32_t a0_t7306 = (uint32_t)(1ULL);
uint32_t a0_t7307 = (uint32_t)((uint64_t)a0_t7305+(uint64_t)a0_t7306);
uint32_t a0_t7308 = (uint32_t)((uint64_t)a0_t7304*(uint64_t)a0_t7307);
uint32_t a0_t7309 = a0_v7296;
uint32_t a0_t7310 = (uint32_t)((uint64_t)a0_t7308*(uint64_t)a0_t7309);
float* a0_t7311 = a0_t7303+a0_t7310;
float* a0_v7312 = a0_t7311;
a0_s6259* a0_t7315 = a0_v7294;
float* a0_t7316 = a0_v7312;
a0_s6270 a0_t7314 = a0_f6549(a0_t7315,a0_t7316);
a0_s6270 a0_v7317 = a0_t7314;
uint32_t a0_t7320 = a0_v7296;
a0_s6265 a0_t7319 = a0_f6469(a0_t7320);
a0_s6265 a0_v7321 = a0_t7319;
uint32_t a0_t7322 = (uint32_t)(1ULL);
uint32_t a0_v7323 = a0_t7322;
while (true) {
uint32_t a0_t7324 = a0_v7323;
uint32_t a0_t7325 = a0_v7257;
bool a0_t7326 = a0_t7324<=a0_t7325;
if (!a0_t7326) break;
{
a0_s6259* a0_t7330 = a0_v7294;
float* a0_t7331 = a0_v7312;
uint32_t a0_t7332 = a0_v7323;
uint32_t a0_t7333 = (uint32_t)(3ULL);
uint32_t a0_t7334 = (uint32_t)((uint64_t)a0_t7332*(uint64_t)a0_t7333);
float* a0_t7335 = a0_t7331+a0_t7334;
a0_s6270 a0_t7329 = a0_f6549(a0_t7330,a0_t7335);
a0_s6270 a0_v7336 = a0_t7329;
a0_s6259* a0_t7339 = a0_v7294;
a0_s6270 a0_t7340 = a0_v7317;
a0_s6270 a0_t7341 = a0_v7336;
a0_s6265 a0_t7342 = a0_v7321;
double a0_t7343 = (double)(108.0);
double a0_t7344 = (double)(23.0);
uint32_t a0_t7345 = a0_v7296;
uint32_t a0_t7346 = (uint32_t)(4ULL);
uint32_t a0_t7347 = (uint32_t)a0_udiv(a0_t7345,a0_t7346,32,1);
double a0_t7348 = (double)a0_t7347;
double a0_t7349 = a0_t7344*a0_t7348;
double a0_t7350 = a0_t7343+a0_t7349;
a0_f6628(a0_t7339,a0_t7340,a0_t7341,a0_t7342,a0_t7350);
a0_unit a0_t7338 = {};
void *a0_p7352 = (void*)&a0_v7317;
a0_s6270 a0_t7353 = a0_v7336;
__builtin_memcpy(a0_p7352,&a0_t7353,sizeof(a0_t7353));
void *a0_p7355 = (void*)&a0_v7323;
uint32_t a0_t7355;
__builtin_memcpy(&a0_t7355,a0_p7355,sizeof(a0_t7355));
uint32_t a0_t7356 = (uint32_t)(1ULL);
uint32_t a0_t7357 = (uint32_t)((uint64_t)a0_t7355+(uint64_t)a0_t7356);
__builtin_memcpy(a0_p7355,&a0_t7357,sizeof(a0_t7357));
}
}
void *a0_p7359 = (void*)&a0_v7296;
uint32_t a0_t7359;
__builtin_memcpy(&a0_t7359,a0_p7359,sizeof(a0_t7359));
uint32_t a0_t7360 = (uint32_t)(1ULL);
uint32_t a0_t7361 = (uint32_t)((uint64_t)a0_t7359+(uint64_t)a0_t7360);
__builtin_memcpy(a0_p7359,&a0_t7361,sizeof(a0_t7361));
}
}
void *a0_p7363 = (void*)&a0_v7296;
uint32_t a0_t7364 = (uint32_t)(0ULL);
__builtin_memcpy(a0_p7363,&a0_t7364,sizeof(a0_t7364));
while (true) {
uint32_t a0_t7366 = a0_v7296;
uint32_t a0_t7367 = a0_v7259;
bool a0_t7368 = a0_t7366<a0_t7367;
if (!a0_t7368) break;
{
a0_s6259* a0_t7372 = a0_v7294;
float* a0_t7373 = a0_v7255;
int64_t a0_t7374 = (int64_t)(64ULL);
float* a0_t7375 = a0_t7373+a0_t7374;
uint32_t a0_t7376 = (uint32_t)(3ULL);
uint32_t a0_t7377 = a0_v7257;
uint32_t a0_t7378 = (uint32_t)(1ULL);
uint32_t a0_t7379 = (uint32_t)((uint64_t)a0_t7377+(uint64_t)a0_t7378);
uint32_t a0_t7380 = (uint32_t)((uint64_t)a0_t7376*(uint64_t)a0_t7379);
uint32_t a0_t7381 = a0_v7296;
uint32_t a0_t7382 = (uint32_t)((uint64_t)a0_t7380*(uint64_t)a0_t7381);
float* a0_t7383 = a0_t7375+a0_t7382;
uint32_t a0_t7384 = a0_v7257;
double a0_t7385 = a0_v7172;
uint32_t a0_t7386 = a0_v7296;
a0_f6993(a0_t7372,a0_t7383,a0_t7384,a0_t7385,a0_t7386);
a0_unit a0_t7371 = {};
void *a0_p7388 = (void*)&a0_v7296;
uint32_t a0_t7388;
__builtin_memcpy(&a0_t7388,a0_p7388,sizeof(a0_t7388));
uint32_t a0_t7389 = (uint32_t)(3ULL);
uint32_t a0_t7390 = (uint32_t)((uint64_t)a0_t7388+(uint64_t)a0_t7389);
__builtin_memcpy(a0_p7388,&a0_t7390,sizeof(a0_t7390));
}
}
int32_t a0_t7392 = (int32_t)(0ULL);
return a0_t7392;
}
static a0_s5550 a0_f5554(double a0_v5555,double a0_v5556,double a0_v5557,double a0_v5558,double a0_v5559,double a0_v5560,double a0_v5561) {
double a0_t5563 = (double)(1.0);
double a0_t5564 = a0_v5555;
double a0_t5565 = a0_t5563-a0_t5564;
double a0_v5566 = a0_t5565;
double a0_t5569 = a0_v5566;
double a0_t5570 = a0_v5566;
double a0_t5571 = a0_t5569*a0_t5570;
double a0_t5572 = a0_v5556;
double a0_t5573 = a0_t5571*a0_t5572;
double a0_t5574 = (double)(2.0);
double a0_t5575 = a0_v5566;
double a0_t5576 = a0_t5574*a0_t5575;
double a0_t5577 = a0_v5555;
double a0_t5578 = a0_t5576*a0_t5577;
double a0_t5579 = a0_v5558;
double a0_t5580 = a0_t5578*a0_t5579;
double a0_t5581 = a0_t5573+a0_t5580;
double a0_t5582 = a0_v5555;
double a0_t5583 = a0_v5555;
double a0_t5584 = a0_t5582*a0_t5583;
double a0_t5585 = a0_v5560;
double a0_t5586 = a0_t5584*a0_t5585;
double a0_t5587 = a0_t5581+a0_t5586;
double a0_t5589 = a0_v5566;
double a0_t5590 = a0_v5566;
double a0_t5591 = a0_t5589*a0_t5590;
double a0_t5592 = a0_v5557;
double a0_t5593 = a0_t5591*a0_t5592;
double a0_t5594 = (double)(2.0);
double a0_t5595 = a0_v5566;
double a0_t5596 = a0_t5594*a0_t5595;
double a0_t5597 = a0_v5555;
double a0_t5598 = a0_t5596*a0_t5597;
double a0_t5599 = a0_v5559;
double a0_t5600 = a0_t5598*a0_t5599;
double a0_t5601 = a0_t5593+a0_t5600;
double a0_t5602 = a0_v5555;
double a0_t5603 = a0_v5555;
double a0_t5604 = a0_t5602*a0_t5603;
double a0_t5605 = a0_v5561;
double a0_t5606 = a0_t5604*a0_t5605;
double a0_t5607 = a0_t5601+a0_t5606;
a0_s5550 a0_t5567;
a0_t5567.a0_m5552 = a0_t5587;
a0_t5567.a0_m5553 = a0_t5607;
return a0_t5567;
}
static a0_s5550 a0_f5609(double a0_v5610) {
double a0_t5612 = a0_v5610;
double a0_t5613 = (double)(6.0);
bool a0_t5614 = a0_t5612<a0_t5613;
if (a0_t5614) {
double a0_t5618 = (double)(211.0);
double a0_t5620 = (double)(512.0);
double a0_t5621 = (double)(20.0);
double a0_t5622 = a0_v5610;
double a0_t5623 = a0_t5621*a0_t5622;
double a0_t5624 = a0_t5620-a0_t5623;
a0_s5550 a0_t5616;
a0_t5616.a0_m5552 = a0_t5618;
a0_t5616.a0_m5553 = a0_t5624;
return a0_t5616;
}
double a0_t5627 = a0_v5610;
double a0_t5628 = (double)(12.0);
bool a0_t5629 = a0_t5627<a0_t5628;
if (a0_t5629) {
double a0_t5633 = a0_v5610;
double a0_t5634 = (double)(6.0);
double a0_t5635 = a0_t5633-a0_t5634;
double a0_t5636 = (double)(6.0);
double a0_t5637 = a0_t5635/a0_t5636;
double a0_t5638 = (double)(211.0);
double a0_t5639 = (double)(392.0);
double a0_t5640 = (double)(211.0);
double a0_t5641 = (double)(319.0);
double a0_t5642 = (double)(271.0);
double a0_t5643 = (double)(287.0);
a0_s5550 a0_t5632 = a0_f5554(a0_t5637,a0_t5638,a0_t5639,a0_t5640,a0_t5641,a0_t5642,a0_t5643);
return a0_t5632;
}
double a0_t5646 = a0_v5610;
double a0_t5647 = (double)(22.0);
bool a0_t5648 = a0_t5646<a0_t5647;
if (a0_t5648) {
double a0_t5652 = (double)(271.0);
double a0_t5653 = (double)(18.7);
double a0_t5654 = a0_v5610;
double a0_t5655 = (double)(12.0);
double a0_t5656 = a0_t5654-a0_t5655;
double a0_t5657 = a0_t5653*a0_t5656;
double a0_t5658 = a0_t5652+a0_t5657;
double a0_t5660 = (double)(287.0);
double a0_t5661 = (double)(10.0);
double a0_t5662 = a0_v5610;
double a0_t5663 = (double)(12.0);
double a0_t5664 = a0_t5662-a0_t5663;
double a0_t5665 = a0_t5661*a0_t5664;
double a0_t5666 = a0_t5660-a0_t5665;
a0_s5550 a0_t5650;
a0_t5650.a0_m5552 = a0_t5658;
a0_t5650.a0_m5553 = a0_t5666;
return a0_t5650;
}
double a0_t5669 = a0_v5610;
double a0_t5670 = (double)(27.0);
bool a0_t5671 = a0_t5669<a0_t5670;
if (a0_t5671) {
double a0_t5675 = a0_v5610;
double a0_t5676 = (double)(22.0);
double a0_t5677 = a0_t5675-a0_t5676;
double a0_t5678 = (double)(5.0);
double a0_t5679 = a0_t5677/a0_t5678;
double a0_t5680 = (double)(458.0);
double a0_t5681 = (double)(187.0);
double a0_t5682 = (double)(512.0);
double a0_t5683 = (double)(158.0);
double a0_t5684 = (double)(566.0);
double a0_t5685 = (double)(187.0);
a0_s5550 a0_t5674 = a0_f5554(a0_t5679,a0_t5680,a0_t5681,a0_t5682,a0_t5683,a0_t5684,a0_t5685);
return a0_t5674;
}
double a0_t5688 = a0_v5610;
double a0_t5689 = (double)(39.0);
bool a0_t5690 = a0_t5688<a0_t5689;
if (a0_t5690) {
double a0_t5692 = a0_v5610;
double a0_t5693 = (double)(27.0);
double a0_t5694 = a0_t5692-a0_t5693;
double a0_t5695 = (double)(12.0);
double a0_t5696 = a0_t5694/a0_t5695;
double a0_v5697 = a0_t5696;
double a0_t5700 = (double)(566.0);
double a0_t5701 = (double)(223.0);
double a0_t5702 = a0_v5697;
double a0_t5703 = a0_t5701*a0_t5702;
double a0_t5704 = a0_t5700+a0_t5703;
double a0_t5706 = (double)(187.0);
double a0_t5707 = (double)(118.0);
double a0_t5708 = a0_v5697;
double a0_t5709 = a0_t5707*a0_t5708;
double a0_t5710 = a0_t5706+a0_t5709;
a0_s5550 a0_t5698;
a0_t5698.a0_m5552 = a0_t5704;
a0_t5698.a0_m5553 = a0_t5710;
return a0_t5698;
}
double a0_t5713 = a0_v5610;
double a0_t5714 = (double)(41.0);
bool a0_t5715 = a0_t5713<a0_t5714;
if (a0_t5715) {
double a0_t5719 = a0_v5610;
double a0_t5720 = (double)(39.0);
double a0_t5721 = a0_t5719-a0_t5720;
double a0_t5722 = (double)(2.0);
double a0_t5723 = a0_t5721/a0_t5722;
double a0_t5724 = (double)(789.0);
double a0_t5725 = (double)(305.0);
double a0_t5726 = (double)(813.0);
double a0_t5727 = (double)(318.0);
double a0_t5728 = (double)(813.0);
double a0_t5729 = (double)(342.0);
a0_s5550 a0_t5718 = a0_f5554(a0_t5723,a0_t5724,a0_t5725,a0_t5726,a0_t5727,a0_t5728,a0_t5729);
return a0_t5718;
}
double a0_t5732 = a0_v5610;
double a0_t5733 = (double)(44.0);
bool a0_t5734 = a0_t5732<a0_t5733;
if (a0_t5734) {
double a0_t5738 = (double)(813.0);
double a0_t5740 = (double)(342.0);
double a0_t5741 = (double)(53.0);
double a0_t5742 = a0_v5610;
double a0_t5743 = (double)(41.0);
double a0_t5744 = a0_t5742-a0_t5743;
double a0_t5745 = a0_t5741*a0_t5744;
double a0_t5746 = (double)(3.0);
double a0_t5747 = a0_t5745/a0_t5746;
double a0_t5748 = a0_t5740+a0_t5747;
a0_s5550 a0_t5736;
a0_t5736.a0_m5552 = a0_t5738;
a0_t5736.a0_m5553 = a0_t5748;
return a0_t5736;
}
double a0_t5751 = a0_v5610;
double a0_t5752 = (double)(45.0);
bool a0_t5753 = a0_t5751<a0_t5752;
if (a0_t5753) {
double a0_t5757 = a0_v5610;
double a0_t5758 = (double)(44.0);
double a0_t5759 = a0_t5757-a0_t5758;
double a0_t5760 = (double)(813.0);
double a0_t5761 = (double)(395.0);
double a0_t5762 = (double)(813.0);
double a0_t5763 = (double)(413.0);
double a0_t5764 = (double)(799.0);
double a0_t5765 = (double)(420.0);
a0_s5550 a0_t5756 = a0_f5554(a0_t5759,a0_t5760,a0_t5761,a0_t5762,a0_t5763,a0_t5764,a0_t5765);
return a0_t5756;
}
double a0_t5768 = a0_v5610;
double a0_t5769 = (double)(47.0);
bool a0_t5770 = a0_t5768<a0_t5769;
if (a0_t5770) {
double a0_t5774 = (double)(799.0);
double a0_t5775 = (double)(20.5);
double a0_t5776 = a0_v5610;
double a0_t5777 = (double)(45.0);
double a0_t5778 = a0_t5776-a0_t5777;
double a0_t5779 = a0_t5775*a0_t5778;
double a0_t5780 = a0_t5774-a0_t5779;
double a0_t5782 = (double)(420.0);
double a0_t5783 = (double)(10.5);
double a0_t5784 = a0_v5610;
double a0_t5785 = (double)(45.0);
double a0_t5786 = a0_t5784-a0_t5785;
double a0_t5787 = a0_t5783*a0_t5786;
double a0_t5788 = a0_t5782+a0_t5787;
a0_s5550 a0_t5772;
a0_t5772.a0_m5552 = a0_t5780;
a0_t5772.a0_m5553 = a0_t5788;
return a0_t5772;
}
double a0_t5791 = a0_v5610;
double a0_t5792 = (double)(49.0);
bool a0_t5793 = a0_t5791<a0_t5792;
if (a0_t5793) {
double a0_t5797 = a0_v5610;
double a0_t5798 = (double)(47.0);
double a0_t5799 = a0_t5797-a0_t5798;
double a0_t5800 = (double)(2.0);
double a0_t5801 = a0_t5799/a0_t5800;
double a0_t5802 = (double)(758.0);
double a0_t5803 = (double)(441.0);
double a0_t5804 = (double)(747.0);
double a0_t5805 = (double)(446.0);
double a0_t5806 = (double)(734.0);
double a0_t5807 = (double)(439.0);
a0_s5550 a0_t5796 = a0_f5554(a0_t5801,a0_t5802,a0_t5803,a0_t5804,a0_t5805,a0_t5806,a0_t5807);
return a0_t5796;
}
double a0_t5810 = a0_v5610;
double a0_t5811 = (double)(62.0);
bool a0_t5812 = a0_t5810<a0_t5811;
if (a0_t5812) {
double a0_t5814 = a0_v5610;
double a0_t5815 = (double)(49.0);
double a0_t5816 = a0_t5814-a0_t5815;
double a0_t5817 = (double)(13.0);
double a0_t5818 = a0_t5816/a0_t5817;
double a0_v5819 = a0_t5818;
double a0_t5822 = (double)(734.0);
double a0_t5823 = (double)(256.0);
double a0_t5824 = a0_v5819;
double a0_t5825 = a0_t5823*a0_t5824;
double a0_t5826 = a0_t5822-a0_t5825;
double a0_t5828 = (double)(439.0);
double a0_t5829 = (double)(139.0);
double a0_t5830 = a0_v5819;
double a0_t5831 = a0_t5829*a0_t5830;
double a0_t5832 = a0_t5828-a0_t5831;
a0_s5550 a0_t5820;
a0_t5820.a0_m5552 = a0_t5826;
a0_t5820.a0_m5553 = a0_t5832;
return a0_t5820;
}
double a0_t5835 = a0_v5610;
double a0_t5836 = (double)(66.0);
bool a0_t5837 = a0_t5835<a0_t5836;
if (a0_t5837) {
double a0_t5841 = (double)(478.0);
double a0_t5842 = (double)(19.75);
double a0_t5843 = a0_v5610;
double a0_t5844 = (double)(62.0);
double a0_t5845 = a0_t5843-a0_t5844;
double a0_t5846 = a0_t5842*a0_t5845;
double a0_t5847 = a0_t5841-a0_t5846;
double a0_t5849 = (double)(300.0);
double a0_t5850 = (double)(10.5);
double a0_t5851 = a0_v5610;
double a0_t5852 = (double)(62.0);
double a0_t5853 = a0_t5851-a0_t5852;
double a0_t5854 = a0_t5850*a0_t5853;
double a0_t5855 = a0_t5849+a0_t5854;
a0_s5550 a0_t5839;
a0_t5839.a0_m5552 = a0_t5847;
a0_t5839.a0_m5553 = a0_t5855;
return a0_t5839;
}
double a0_t5858 = a0_v5610;
double a0_t5859 = (double)(70.0);
bool a0_t5860 = a0_t5858<a0_t5859;
if (a0_t5860) {
double a0_t5864 = a0_v5610;
double a0_t5865 = (double)(66.0);
double a0_t5866 = a0_t5864-a0_t5865;
double a0_t5867 = (double)(4.0);
double a0_t5868 = a0_t5866/a0_t5867;
double a0_t5869 = (double)(399.0);
double a0_t5870 = (double)(342.0);
double a0_t5871 = (double)(354.0);
double a0_t5872 = (double)(366.0);
double a0_t5873 = (double)(354.0);
double a0_t5874 = (double)(432.0);
a0_s5550 a0_t5863 = a0_f5554(a0_t5868,a0_t5869,a0_t5870,a0_t5871,a0_t5872,a0_t5873,a0_t5874);
return a0_t5863;
}
double a0_t5879 = (double)(354.0);
double a0_t5881 = (double)(432.0);
double a0_t5882 = (double)(20.0);
double a0_t5883 = a0_v5610;
double a0_t5884 = (double)(70.0);
double a0_t5885 = a0_t5883-a0_t5884;
double a0_t5886 = a0_t5882*a0_t5885;
double a0_t5887 = a0_t5881+a0_t5886;
a0_s5550 a0_t5877;
a0_t5877.a0_m5552 = a0_t5879;
a0_t5877.a0_m5553 = a0_t5887;
return a0_t5877;
}
static a0_s5550 a0_f5889(double a0_v5890) {
double a0_t5892;
double a0_t5893 = a0_v5890;
double a0_t5894 = (double)(0.5);
bool a0_t5895 = a0_t5893<=a0_t5894;
if (a0_t5895) {
double a0_t5897 = a0_v5890;
a0_t5892 = a0_t5897;goto a0_yield5892;
}
else {
{
double a0_t5901 = (double)(1.0);
double a0_t5902 = a0_v5890;
double a0_t5903 = a0_t5901-a0_t5902;
a0_t5892 = a0_t5903;goto a0_yield5892;
}
}
a0_yield5892:;
double a0_v5905 = a0_t5892;
double a0_t5908 = (double)(148.0);
double a0_t5909 = a0_v5905;
double a0_t5910 = a0_t5908*a0_t5909;
a0_s5550 a0_t5907 = a0_f5609(a0_t5910);
a0_s5550 a0_v5911 = a0_t5907;
a0_s5550 a0_t5912 = a0_v5911;
double a0_t5913 = a0_t5912.a0_m5553;
double a0_t5914 = (double)(512.0);
double a0_t5915 = a0_t5913-a0_t5914;
double a0_t5916 = (double)(414.0);
double a0_t5917 = a0_t5915/a0_t5916;
double a0_v5918 = a0_t5917;
a0_s5550 a0_t5921 = a0_v5911;
double a0_t5922 = a0_t5921.a0_m5552;
double a0_t5923 = (double)(512.0);
double a0_t5924 = a0_t5922-a0_t5923;
double a0_t5925 = (double)(414.0);
double a0_t5926 = a0_t5924/a0_t5925;
double a0_t5928;
double a0_t5929 = a0_v5890;
double a0_t5930 = (double)(0.5);
bool a0_t5931 = a0_t5929<=a0_t5930;
if (a0_t5931) {
double a0_t5933 = a0_v5918;
a0_t5928 = a0_t5933;goto a0_yield5928;
}
else {
{
double a0_t5937 = a0_v5918;
double a0_t5938 = -a0_t5937;
a0_t5928 = a0_t5938;goto a0_yield5928;
}
}
a0_yield5928:;
a0_s5550 a0_t5919;
a0_t5919.a0_m5552 = a0_t5926;
a0_t5919.a0_m5553 = a0_t5928;
return a0_t5919;
}
static void a0_f5941(float* a0_v5942,a0_s4697* a0_v5943,double* a0_v5944,uint32_t a0_v5945,uint32_t a0_v5946) {
double* a0_t5948 = a0_v5944;
int64_t a0_t5949 = (int64_t)(10ULL);
void *a0_p5950 = (uint8_t*)a0_t5948 + (intptr_t)a0_t5949 * (intptr_t)sizeof(double);
double a0_t5950;
__builtin_memcpy(&a0_t5950,a0_p5950,sizeof(a0_t5950));
double a0_v5951 = a0_t5950;
double* a0_t5952 = a0_v5944;
int64_t a0_t5953 = (int64_t)(11ULL);
void *a0_p5954 = (uint8_t*)a0_t5952 + (intptr_t)a0_t5953 * (intptr_t)sizeof(double);
double a0_t5954;
__builtin_memcpy(&a0_t5954,a0_p5954,sizeof(a0_t5954));
double a0_v5955 = a0_t5954;
uint32_t a0_t5956 = (uint32_t)(0ULL);
uint32_t a0_v5957 = a0_t5956;
while (true) {
uint32_t a0_t5958 = a0_v5957;
uint32_t a0_t5959 = a0_v5946;
bool a0_t5960 = a0_t5958<a0_t5959;
if (!a0_t5960) break;
{
uint32_t a0_t5962 = a0_v5957;
double a0_t5963 = (double)a0_t5962;
uint32_t a0_t5964 = a0_v5946;
double a0_t5965 = (double)a0_t5964;
double a0_t5966 = a0_t5963/a0_t5965;
double a0_v5967 = a0_t5966;
double a0_t5968 = a0_c4696;
double a0_t5969 = a0_v5967;
double a0_t5970 = a0_t5968*a0_t5969;
double a0_v5971 = a0_t5970;
a0_s4697* a0_t5972 = a0_v5943;
void *a0_p5973 = (uint8_t*)a0_t5972 + 160ULL;
uint32_t a0_t5974 = a0_v5957;
uint32_t a0_t5975 = (uint32_t)(12ULL);
uint32_t a0_t5976 = (uint32_t)a0_udiv(a0_t5974,a0_t5975,32,1);
if((uint64_t)a0_t5976>=12ULL)__builtin_trap();
void *a0_p5977 = (uint8_t*)a0_p5973 + (intptr_t)a0_t5976 * (intptr_t)sizeof(double);
double a0_t5977;
__builtin_memcpy(&a0_t5977,a0_p5977,sizeof(a0_t5977));
double a0_v5978 = a0_t5977;
uint32_t a0_t5979 = (uint32_t)(0ULL);
uint32_t a0_v5980 = a0_t5979;
while (true) {
uint32_t a0_t5981 = a0_v5980;
uint32_t a0_t5982 = a0_v5945;
bool a0_t5983 = a0_t5981<=a0_t5982;
if (!a0_t5983) break;
{
uint32_t a0_t5985 = a0_v5980;
double a0_t5986 = (double)a0_t5985;
uint32_t a0_t5987 = a0_v5945;
double a0_t5988 = (double)a0_t5987;
double a0_t5989 = a0_t5986/a0_t5988;
double a0_v5990 = a0_t5989;
double a0_t5993 = a0_v5951;
double a0_t5994 = (double)(0.21);
double a0_t5995 = (double)(1.0);
double a0_t5996 = a0_v5990;
double a0_t5997 = a0_t5995-a0_t5996;
double a0_t5998 = a0_t5994*a0_t5997;
double a0_t5999 = a0_t5993-a0_t5998;
double a0_t6000 = (double)(0.12);
double a0_t6001 = a0_v5967;
double a0_t6002 = a0_t6000*a0_t6001;
double a0_t6003 = a0_t5999-a0_t6002;
double a0_t6004 = (double)(0.86);
double a0_t6005 = a0_t6003/a0_t6004;
double a0_t5992 = a0_f4734(a0_t6005);
double a0_v6006 = a0_t5992;
double a0_t6009 = a0_v5955;
double a0_t6010 = (double)(0.11);
double a0_t6011 = a0_v5967;
double a0_t6012 = a0_t6010*a0_t6011;
double a0_t6013 = a0_t6009-a0_t6012;
double a0_t6014 = (double)(0.19);
double a0_t6015 = (double)(1.0);
double a0_t6016 = a0_v5990;
double a0_t6017 = a0_t6015-a0_t6016;
double a0_t6018 = a0_t6014*a0_t6017;
double a0_t6019 = a0_t6013-a0_t6018;
double a0_t6020 = (double)(0.70);
double a0_t6021 = a0_t6019/a0_t6020;
double a0_t6008 = a0_f4734(a0_t6021);
double a0_v6022 = a0_t6008;
double a0_t6023 = (double)(1.0);
double a0_t6024 = a0_v6006;
double a0_t6025 = a0_t6023-a0_t6024;
double a0_t6026 = (double)(1.0);
double a0_t6027 = (double)(0.48);
double a0_t6028 = (double)(1.0);
double a0_t6029 = a0_v5990;
double a0_t6030 = a0_t6028-a0_t6029;
double a0_t6031 = a0_t6027*a0_t6030;
double a0_t6032 = a0_t6026+a0_t6031;
double a0_t6033 = a0_t6025*a0_t6032;
double a0_v6034 = a0_t6033;
double a0_t6035 = a0_c4696;
double a0_t6036 = a0_v5990;
double a0_t6037 = a0_t6035*a0_t6036;
double a0_t6038 = a0_v5951;
double a0_t6039 = (double)(0.42);
double a0_t6040 = a0_t6038*a0_t6039;
double a0_t6041 = a0_t6037+a0_t6040;
double a0_t6042 = (double)(0.014);
double a0_t6043 = a0_v5978;
double a0_t6044 = a0_t6042*a0_t6043;
double a0_t6045 = a0_t6041+a0_t6044;
double a0_t6046 = a0_v5971;
double a0_t6047 = a0_v6034;
double a0_t6048 = a0_t6046*a0_t6047;
double a0_t6049 = (double)(0.83);
double a0_t6050 = a0_t6048*a0_t6049;
double a0_t6051 = a0_t6045+a0_t6050;
double a0_v6052 = a0_t6051;
double a0_t6055 = a0_v5990;
a0_s5550 a0_t6054 = a0_f5889(a0_t6055);
a0_s5550 a0_v6056 = a0_t6054;
a0_s5550 a0_t6057 = a0_v6056;
double a0_t6058 = a0_t6057.a0_m5552;
double a0_t6059 = a0_v6006;
double a0_t6060 = a0_t6058*a0_t6059;
double a0_t6061 = (double)(1.0);
double a0_t6062 = a0_v6006;
double a0_t6063 = a0_t6061-a0_t6062;
double a0_t6064 = (double)(0.31);
double a0_t6065 = a0_t6063*a0_t6064;
double a0_t6068 = (double)(2.0);
double a0_t6069 = a0_v6052;
double a0_t6070 = a0_t6068*a0_t6069;
double a0_t6067 = cos(a0_t6070);
double a0_t6071 = a0_t6065*a0_t6067;
double a0_t6072 = a0_t6060+a0_t6071;
double a0_v6073 = a0_t6072;
a0_s5550 a0_t6074 = a0_v6056;
double a0_t6075 = a0_t6074.a0_m5553;
double a0_t6076 = a0_v6006;
double a0_t6077 = a0_t6075*a0_t6076;
double a0_t6078 = (double)(1.0);
double a0_t6079 = a0_v6006;
double a0_t6080 = a0_t6078-a0_t6079;
double a0_t6081 = (double)(0.31);
double a0_t6082 = a0_t6080*a0_t6081;
double a0_t6085 = (double)(2.0);
double a0_t6086 = a0_v6052;
double a0_t6087 = a0_t6085*a0_t6086;
double a0_t6084 = sin(a0_t6087);
double a0_t6088 = a0_t6082*a0_t6084;
double a0_t6089 = a0_t6077+a0_t6088;
double a0_v6090 = a0_t6089;
double a0_t6091 = (double)(0.041);
double a0_t6092 = (double)(0.010);
double a0_t6093 = a0_v5978;
double a0_t6094 = a0_t6092*a0_t6093;
double a0_t6095 = a0_t6091+a0_t6094;
double a0_v6096 = a0_t6095;
void *a0_p6097 = (void*)&a0_v6073;
double a0_t6097;
__builtin_memcpy(&a0_t6097,a0_p6097,sizeof(a0_t6097));
double a0_t6098 = a0_v6096;
double a0_t6101 = a0_v5971;
double a0_t6102 = (double)(3.0);
double a0_t6103 = a0_v6052;
double a0_t6104 = a0_t6102*a0_t6103;
double a0_t6105 = a0_t6101+a0_t6104;
double a0_t6106 = a0_v5951;
double a0_t6107 = a0_t6105+a0_t6106;
double a0_t6100 = cos(a0_t6107);
double a0_t6108 = a0_t6098*a0_t6100;
double a0_t6109 = a0_t6097+a0_t6108;
__builtin_memcpy(a0_p6097,&a0_t6109,sizeof(a0_t6109));
void *a0_p6110 = (void*)&a0_v6090;
double a0_t6110;
__builtin_memcpy(&a0_t6110,a0_p6110,sizeof(a0_t6110));
double a0_t6111 = a0_v6096;
double a0_t6114 = a0_v5971;
double a0_t6115 = (double)(3.0);
double a0_t6116 = a0_v6052;
double a0_t6117 = a0_t6115*a0_t6116;
double a0_t6118 = a0_t6114+a0_t6117;
double a0_t6119 = a0_v5951;
double a0_t6120 = a0_t6118+a0_t6119;
double a0_t6113 = sin(a0_t6120);
double a0_t6121 = a0_t6111*a0_t6113;
double a0_t6122 = a0_t6110+a0_t6121;
__builtin_memcpy(a0_p6110,&a0_t6122,sizeof(a0_t6122));
double a0_t6123 = (double)(0.044);
a0_s4697* a0_t6124 = a0_v5943;
void *a0_p6125 = (uint8_t*)a0_t6124 + 160ULL;
int64_t a0_t6126 = (int64_t)(7ULL);
if((uint64_t)a0_t6126>=12ULL)__builtin_trap();
void *a0_p6127 = (uint8_t*)a0_p6125 + (intptr_t)a0_t6126 * (intptr_t)sizeof(double);
double a0_t6127;
__builtin_memcpy(&a0_t6127,a0_p6127,sizeof(a0_t6127));
double a0_t6128 = a0_t6123*a0_t6127;
double a0_t6129 = (double)(4.9);
double a0_t6130 = a0_v6034;
double a0_t6131 = a0_t6129*a0_t6130;
double a0_t6132 = a0_t6128-a0_t6131;
double a0_t6133 = a0_v6022;
double a0_t6134 = (double)(1.0);
double a0_t6135 = (double)(0.58);
double a0_t6136 = a0_v5978;
double a0_t6137 = a0_t6135*a0_t6136;
double a0_t6138 = a0_t6134+a0_t6137;
double a0_t6139 = a0_t6133*a0_t6138;
double a0_t6140 = a0_t6132+a0_t6139;
double a0_v6141 = a0_t6140;
double a0_t6142 = (double)(1.0);
double a0_t6143 = a0_v6034;
double a0_t6144 = (double)(2.8);
double a0_t6145 = (double)(0.86);
double a0_t6146 = a0_v5978;
double a0_t6147 = a0_t6145*a0_t6146;
double a0_t6148 = a0_t6144+a0_t6147;
double a0_t6149 = a0_t6143*a0_t6148;
double a0_t6150 = a0_t6142+a0_t6149;
double a0_t6151 = a0_v6022;
double a0_t6152 = a0_v6022;
double a0_t6153 = a0_t6151*a0_t6152;
double a0_t6154 = (double)(9.3);
double a0_t6155 = (double)(2.0);
double a0_t6156 = a0_v5978;
double a0_t6157 = a0_t6155*a0_t6156;
double a0_t6158 = a0_t6154+a0_t6157;
double a0_t6159 = a0_t6153*a0_t6158;
double a0_t6160 = a0_t6150+a0_t6159;
double a0_v6161 = a0_t6160;
uint32_t a0_t6162 = (uint32_t)(64ULL);
uint32_t a0_t6163 = (uint32_t)(3ULL);
uint32_t a0_t6164 = a0_v5957;
uint32_t a0_t6165 = a0_v5945;
uint32_t a0_t6166 = (uint32_t)(1ULL);
uint32_t a0_t6167 = (uint32_t)((uint64_t)a0_t6165+(uint64_t)a0_t6166);
uint32_t a0_t6168 = (uint32_t)((uint64_t)a0_t6164*(uint64_t)a0_t6167);
uint32_t a0_t6169 = a0_v5980;
uint32_t a0_t6170 = (uint32_t)((uint64_t)a0_t6168+(uint64_t)a0_t6169);
uint32_t a0_t6171 = (uint32_t)((uint64_t)a0_t6163*(uint64_t)a0_t6170);
uint32_t a0_t6172 = (uint32_t)((uint64_t)a0_t6162+(uint64_t)a0_t6171);
uint32_t a0_v6173 = a0_t6172;
float* a0_t6174 = a0_v5942;
uint32_t a0_t6175 = a0_v6173;
void *a0_p6176 = (uint8_t*)a0_t6174 + (intptr_t)a0_t6175 * (intptr_t)sizeof(float);
double a0_t6177 = a0_v6161;
double a0_t6178 = a0_v6073;
double a0_t6181 = a0_v6141;
double a0_t6180 = cos(a0_t6181);
double a0_t6182 = a0_t6178*a0_t6180;
double a0_t6183 = a0_v6090;
double a0_t6186 = a0_v6141;
double a0_t6185 = sin(a0_t6186);
double a0_t6187 = a0_t6183*a0_t6185;
double a0_t6188 = a0_t6182-a0_t6187;
double a0_t6189 = a0_t6177*a0_t6188;
float a0_t6190 = (float)a0_t6189;
__builtin_memcpy(a0_p6176,&a0_t6190,sizeof(a0_t6190));
float* a0_t6192 = a0_v5942;
uint32_t a0_t6193 = a0_v6173;
uint32_t a0_t6194 = (uint32_t)(1ULL);
uint32_t a0_t6195 = (uint32_t)((uint64_t)a0_t6193+(uint64_t)a0_t6194);
void *a0_p6196 = (uint8_t*)a0_t6192 + (intptr_t)a0_t6195 * (intptr_t)sizeof(float);
double a0_t6197 = a0_v6161;
double a0_t6198 = a0_v6073;
double a0_t6201 = a0_v6141;
double a0_t6200 = sin(a0_t6201);
double a0_t6202 = a0_t6198*a0_t6200;
double a0_t6203 = a0_v6090;
double a0_t6206 = a0_v6141;
double a0_t6205 = cos(a0_t6206);
double a0_t6207 = a0_t6203*a0_t6205;
double a0_t6208 = a0_t6202+a0_t6207;
double a0_t6209 = a0_t6197*a0_t6208;
float a0_t6210 = (float)a0_t6209;
__builtin_memcpy(a0_p6196,&a0_t6210,sizeof(a0_t6210));
float* a0_t6212 = a0_v5942;
uint32_t a0_t6213 = a0_v6173;
uint32_t a0_t6214 = (uint32_t)(2ULL);
uint32_t a0_t6215 = (uint32_t)((uint64_t)a0_t6213+(uint64_t)a0_t6214);
void *a0_p6216 = (uint8_t*)a0_t6212 + (intptr_t)a0_t6215 * (intptr_t)sizeof(float);
double a0_t6217 = (double)(1.0);
double a0_t6218 = a0_v6022;
double a0_t6219 = a0_t6217-a0_t6218;
double a0_t6220 = (double)(0.53);
double a0_t6221 = (double)(0.47);
double a0_t6222 = a0_v6006;
double a0_t6223 = a0_t6221*a0_t6222;
double a0_t6224 = a0_t6220+a0_t6223;
double a0_t6225 = a0_t6219*a0_t6224;
double a0_t6226 = (double)(0.74);
double a0_t6227 = (double)(0.26);
double a0_t6230 = a0_v5971;
double a0_t6231 = (double)(2.0);
double a0_t6232 = a0_v6052;
double a0_t6233 = a0_t6231*a0_t6232;
double a0_t6234 = a0_t6230+a0_t6233;
double a0_t6235 = a0_v5951;
double a0_t6236 = a0_t6234+a0_t6235;
double a0_t6229 = sin(a0_t6236);
double a0_t6237 = a0_t6227*a0_t6229;
double a0_t6238 = a0_t6226+a0_t6237;
double a0_t6239 = a0_t6225*a0_t6238;
float a0_t6240 = (float)a0_t6239;
__builtin_memcpy(a0_p6216,&a0_t6240,sizeof(a0_t6240));
void *a0_p6242 = (void*)&a0_v5980;
uint32_t a0_t6242;
__builtin_memcpy(&a0_t6242,a0_p6242,sizeof(a0_t6242));
uint32_t a0_t6243 = (uint32_t)(1ULL);
uint32_t a0_t6244 = (uint32_t)((uint64_t)a0_t6242+(uint64_t)a0_t6243);
__builtin_memcpy(a0_p6242,&a0_t6244,sizeof(a0_t6244));
}
}
void *a0_p6246 = (void*)&a0_v5957;
uint32_t a0_t6246;
__builtin_memcpy(&a0_t6246,a0_p6246,sizeof(a0_t6246));
uint32_t a0_t6247 = (uint32_t)(1ULL);
uint32_t a0_t6248 = (uint32_t)((uint64_t)a0_t6246+(uint64_t)a0_t6247);
__builtin_memcpy(a0_p6246,&a0_t6248,sizeof(a0_t6248));
}
}
}
static a0_s2149 a0_f7945(void) {
uint64_t a0_t7951 = (uint64_t)(0ULL);
a0_s2140* a0_t7950 = (a0_s2140*)(uintptr_t)a0_t7951;
uint64_t a0_t7953 = (uint64_t)(0ULL);
uint64_t a0_t7955 = (uint64_t)(0ULL);
a0_s2149 a0_t7948;
a0_t7948.a0_m7549 = a0_t7950;
a0_t7948.a0_m7550 = a0_t7953;
a0_t7948.a0_m7551 = a0_t7955;
return a0_t7948;
}
static void a0_f7957(a0_s2149* a0_v7977) {
a0_s2149* a0_t7963 = a0_v7977;
void *a0_p7962 = (uint8_t*)a0_t7963 + 0ULL;
a0_s2140* a0_t7962;
__builtin_memcpy(&a0_t7962,a0_p7962,sizeof(a0_t7962));
a0_f8442(a0_t7962);
a0_unit a0_t7960 = {};
a0_s2149* a0_t7966 = a0_v7977;
void *a0_p7965 = (uint8_t*)a0_t7966 + 0ULL;
uint64_t a0_t7968 = (uint64_t)(0ULL);
a0_s2140* a0_t7967 = (a0_s2140*)(uintptr_t)a0_t7968;
__builtin_memcpy(a0_p7965,&a0_t7967,sizeof(a0_t7967));
a0_s2149* a0_t7971 = a0_v7977;
void *a0_p7970 = (uint8_t*)a0_t7971 + 8ULL;
uint64_t a0_t7972 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p7970,&a0_t7972,sizeof(a0_t7972));
a0_s2149* a0_t7975 = a0_v7977;
void *a0_p7974 = (uint8_t*)a0_t7975 + 16ULL;
uint64_t a0_t7976 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p7974,&a0_t7976,sizeof(a0_t7976));
}
static bool a0_f7978(a0_s2149* a0_v8064,a0_s2140 a0_v8065) {
uint64_t a0_t7984 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t7983 = (uint64_t)a0_t7984;
uint64_t a0_t7986 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t7985 = (uint64_t)a0_t7986;
uint64_t a0_t7981 = a0_f147(a0_t7983,a0_t7985);
uint64_t a0_v7980 = a0_t7981;
a0_s2149* a0_t7990 = a0_v8064;
void *a0_p7989 = (uint8_t*)a0_t7990 + 8ULL;
uint64_t a0_t7989;
__builtin_memcpy(&a0_t7989,a0_p7989,sizeof(a0_t7989));
uint64_t a0_t7991 = a0_v7980;
bool a0_t7988 = a0_t7989>=a0_t7991;
if (a0_t7988) {
bool a0_t7994 = false;
return a0_t7994;
}
a0_s2149* a0_t7998 = a0_v8064;
void *a0_p7997 = (uint8_t*)a0_t7998 + 8ULL;
uint64_t a0_t7997;
__builtin_memcpy(&a0_t7997,a0_p7997,sizeof(a0_t7997));
uint64_t a0_t7999 = (uint64_t)(1ULL);
uint64_t a0_t7996 = (uint64_t)((uint64_t)a0_t7997+(uint64_t)a0_t7999);
uint64_t a0_v7995 = a0_t7996;
uint64_t a0_t8002 = a0_v7995;
a0_s2149* a0_t8004 = a0_v8064;
void *a0_p8003 = (uint8_t*)a0_t8004 + 16ULL;
uint64_t a0_t8003;
__builtin_memcpy(&a0_t8003,a0_p8003,sizeof(a0_t8003));
bool a0_t8001 = a0_t8002>a0_t8003;
if (a0_t8001) {
uint64_t a0_t8007;
uint64_t a0_t8010 = a0_v7980;
uint64_t a0_t8011 = (uint64_t)(4ULL);
bool a0_t8009 = a0_t8010<a0_t8011;
if (a0_t8009) {
uint64_t a0_t8017 = a0_v7995;
a0_t8007 = a0_t8017;goto a0_yield8007;
}
else {
{
uint64_t a0_t8014 = (uint64_t)(4ULL);
a0_t8007 = a0_t8014;goto a0_yield8007;
}
}
a0_yield8007:;
uint64_t a0_v8006 = a0_t8007;
a0_s2149* a0_t8021 = a0_v8064;
void *a0_p8020 = (uint8_t*)a0_t8021 + 16ULL;
uint64_t a0_t8020;
__builtin_memcpy(&a0_t8020,a0_p8020,sizeof(a0_t8020));
uint64_t a0_t8022 = (uint64_t)(0ULL);
bool a0_t8019 = a0_t8020>a0_t8022;
if (a0_t8019) {
a0_s2149* a0_t8027 = a0_v8064;
void *a0_p8026 = (uint8_t*)a0_t8027 + 16ULL;
uint64_t a0_t8026;
__builtin_memcpy(&a0_t8026,a0_p8026,sizeof(a0_t8026));
uint64_t a0_t8029 = a0_v7980;
uint64_t a0_t8030 = (uint64_t)(2ULL);
uint64_t a0_t8028 = (uint64_t)a0_udiv(a0_t8029,a0_t8030,64,0);
bool a0_t8025 = a0_t8026>a0_t8028;
if (a0_t8025) {
void *a0_p8040 = (void*)&a0_v8006;
uint64_t a0_t8041 = a0_v7995;
__builtin_memcpy(a0_p8040,&a0_t8041,sizeof(a0_t8041));
}
else {
{
void *a0_p8033 = (void*)&a0_v8006;
a0_s2149* a0_t8036 = a0_v8064;
void *a0_p8035 = (uint8_t*)a0_t8036 + 16ULL;
uint64_t a0_t8035;
__builtin_memcpy(&a0_t8035,a0_p8035,sizeof(a0_t8035));
uint64_t a0_t8037 = (uint64_t)(2ULL);
uint64_t a0_t8034 = (uint64_t)((uint64_t)a0_t8035*(uint64_t)a0_t8037);
__builtin_memcpy(a0_p8033,&a0_t8034,sizeof(a0_t8034));
}
}
}
a0_s2149* a0_t8046 = a0_v8064;
uint64_t a0_t8047 = a0_v8006;
bool a0_t8044 = a0_f8479(a0_t8046,a0_t8047);
bool a0_t8043 = !a0_t8044;
if (a0_t8043) {
bool a0_t8050 = false;
return a0_t8050;
}
}
a0_s2149* a0_t8054 = a0_v8064;
void *a0_p8053 = (uint8_t*)a0_t8054 + 0ULL;
a0_s2140* a0_t8053;
__builtin_memcpy(&a0_t8053,a0_p8053,sizeof(a0_t8053));
a0_s2149* a0_t8056 = a0_v8064;
void *a0_p8055 = (uint8_t*)a0_t8056 + 8ULL;
uint64_t a0_t8055;
__builtin_memcpy(&a0_t8055,a0_p8055,sizeof(a0_t8055));
void *a0_p8052 = (uint8_t*)a0_t8053 + (intptr_t)a0_t8055 * (intptr_t)sizeof(a0_s2140);
a0_s2140 a0_t8057 = a0_v8065;
__builtin_memcpy(a0_p8052,&a0_t8057,sizeof(a0_t8057));
a0_s2149* a0_t8060 = a0_v8064;
void *a0_p8059 = (uint8_t*)a0_t8060 + 8ULL;
uint64_t a0_t8061 = a0_v7995;
__builtin_memcpy(a0_p8059,&a0_t8061,sizeof(a0_t8061));
bool a0_t8063 = true;
return a0_t8063;
}
static a0_s1797 a0_f8236(void) {
uint64_t a0_t8242 = (uint64_t)(0ULL);
a0_s1788* a0_t8241 = (a0_s1788*)(uintptr_t)a0_t8242;
uint64_t a0_t8244 = (uint64_t)(0ULL);
uint64_t a0_t8246 = (uint64_t)(0ULL);
a0_s1797 a0_t8239;
a0_t8239.a0_m7552 = a0_t8241;
a0_t8239.a0_m7554 = a0_t8244;
a0_t8239.a0_m7555 = a0_t8246;
return a0_t8239;
}
static void a0_f8264(a0_s1797* a0_v8284) {
a0_s1797* a0_t8270 = a0_v8284;
void *a0_p8269 = (uint8_t*)a0_t8270 + 0ULL;
a0_s1788* a0_t8269;
__builtin_memcpy(&a0_t8269,a0_p8269,sizeof(a0_t8269));
a0_f8648(a0_t8269);
a0_unit a0_t8267 = {};
a0_s1797* a0_t8273 = a0_v8284;
void *a0_p8272 = (uint8_t*)a0_t8273 + 0ULL;
uint64_t a0_t8275 = (uint64_t)(0ULL);
a0_s1788* a0_t8274 = (a0_s1788*)(uintptr_t)a0_t8275;
__builtin_memcpy(a0_p8272,&a0_t8274,sizeof(a0_t8274));
a0_s1797* a0_t8278 = a0_v8284;
void *a0_p8277 = (uint8_t*)a0_t8278 + 8ULL;
uint64_t a0_t8279 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p8277,&a0_t8279,sizeof(a0_t8279));
a0_s1797* a0_t8282 = a0_v8284;
void *a0_p8281 = (uint8_t*)a0_t8282 + 16ULL;
uint64_t a0_t8283 = (uint64_t)(0ULL);
__builtin_memcpy(a0_p8281,&a0_t8283,sizeof(a0_t8283));
}
static bool a0_f8300(a0_s1797* a0_v8386,a0_s1788 a0_v8387) {
uint64_t a0_t8306 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8305 = (uint64_t)a0_t8306;
uint64_t a0_t8308 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8307 = (uint64_t)a0_t8308;
uint64_t a0_t8303 = a0_f147(a0_t8305,a0_t8307);
uint64_t a0_v8302 = a0_t8303;
a0_s1797* a0_t8312 = a0_v8386;
void *a0_p8311 = (uint8_t*)a0_t8312 + 8ULL;
uint64_t a0_t8311;
__builtin_memcpy(&a0_t8311,a0_p8311,sizeof(a0_t8311));
uint64_t a0_t8313 = a0_v8302;
bool a0_t8310 = a0_t8311>=a0_t8313;
if (a0_t8310) {
bool a0_t8316 = false;
return a0_t8316;
}
a0_s1797* a0_t8320 = a0_v8386;
void *a0_p8319 = (uint8_t*)a0_t8320 + 8ULL;
uint64_t a0_t8319;
__builtin_memcpy(&a0_t8319,a0_p8319,sizeof(a0_t8319));
uint64_t a0_t8321 = (uint64_t)(1ULL);
uint64_t a0_t8318 = (uint64_t)((uint64_t)a0_t8319+(uint64_t)a0_t8321);
uint64_t a0_v8317 = a0_t8318;
uint64_t a0_t8324 = a0_v8317;
a0_s1797* a0_t8326 = a0_v8386;
void *a0_p8325 = (uint8_t*)a0_t8326 + 16ULL;
uint64_t a0_t8325;
__builtin_memcpy(&a0_t8325,a0_p8325,sizeof(a0_t8325));
bool a0_t8323 = a0_t8324>a0_t8325;
if (a0_t8323) {
uint64_t a0_t8329;
uint64_t a0_t8332 = a0_v8302;
uint64_t a0_t8333 = (uint64_t)(4ULL);
bool a0_t8331 = a0_t8332<a0_t8333;
if (a0_t8331) {
uint64_t a0_t8339 = a0_v8317;
a0_t8329 = a0_t8339;goto a0_yield8329;
}
else {
{
uint64_t a0_t8336 = (uint64_t)(4ULL);
a0_t8329 = a0_t8336;goto a0_yield8329;
}
}
a0_yield8329:;
uint64_t a0_v8328 = a0_t8329;
a0_s1797* a0_t8343 = a0_v8386;
void *a0_p8342 = (uint8_t*)a0_t8343 + 16ULL;
uint64_t a0_t8342;
__builtin_memcpy(&a0_t8342,a0_p8342,sizeof(a0_t8342));
uint64_t a0_t8344 = (uint64_t)(0ULL);
bool a0_t8341 = a0_t8342>a0_t8344;
if (a0_t8341) {
a0_s1797* a0_t8349 = a0_v8386;
void *a0_p8348 = (uint8_t*)a0_t8349 + 16ULL;
uint64_t a0_t8348;
__builtin_memcpy(&a0_t8348,a0_p8348,sizeof(a0_t8348));
uint64_t a0_t8351 = a0_v8302;
uint64_t a0_t8352 = (uint64_t)(2ULL);
uint64_t a0_t8350 = (uint64_t)a0_udiv(a0_t8351,a0_t8352,64,0);
bool a0_t8347 = a0_t8348>a0_t8350;
if (a0_t8347) {
void *a0_p8362 = (void*)&a0_v8328;
uint64_t a0_t8363 = a0_v8317;
__builtin_memcpy(a0_p8362,&a0_t8363,sizeof(a0_t8363));
}
else {
{
void *a0_p8355 = (void*)&a0_v8328;
a0_s1797* a0_t8358 = a0_v8386;
void *a0_p8357 = (uint8_t*)a0_t8358 + 16ULL;
uint64_t a0_t8357;
__builtin_memcpy(&a0_t8357,a0_p8357,sizeof(a0_t8357));
uint64_t a0_t8359 = (uint64_t)(2ULL);
uint64_t a0_t8356 = (uint64_t)((uint64_t)a0_t8357*(uint64_t)a0_t8359);
__builtin_memcpy(a0_p8355,&a0_t8356,sizeof(a0_t8356));
}
}
}
a0_s1797* a0_t8368 = a0_v8386;
uint64_t a0_t8369 = a0_v8328;
bool a0_t8366 = a0_f8685(a0_t8368,a0_t8369);
bool a0_t8365 = !a0_t8366;
if (a0_t8365) {
bool a0_t8372 = false;
return a0_t8372;
}
}
a0_s1797* a0_t8376 = a0_v8386;
void *a0_p8375 = (uint8_t*)a0_t8376 + 0ULL;
a0_s1788* a0_t8375;
__builtin_memcpy(&a0_t8375,a0_p8375,sizeof(a0_t8375));
a0_s1797* a0_t8378 = a0_v8386;
void *a0_p8377 = (uint8_t*)a0_t8378 + 8ULL;
uint64_t a0_t8377;
__builtin_memcpy(&a0_t8377,a0_p8377,sizeof(a0_t8377));
void *a0_p8374 = (uint8_t*)a0_t8375 + (intptr_t)a0_t8377 * (intptr_t)sizeof(a0_s1788);
a0_s1788 a0_t8379 = a0_v8387;
__builtin_memcpy(a0_p8374,&a0_t8379,sizeof(a0_t8379));
a0_s1797* a0_t8382 = a0_v8386;
void *a0_p8381 = (uint8_t*)a0_t8382 + 8ULL;
uint64_t a0_t8383 = a0_v8317;
__builtin_memcpy(a0_p8381,&a0_t8383,sizeof(a0_t8383));
bool a0_t8385 = true;
return a0_t8385;
}
static void a0_f8442(a0_s2140* a0_v8478) {
uint64_t a0_t8447 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t8448 = (uint64_t)(0ULL);
bool a0_t8446 = a0_t8447==a0_t8448;
bool a0_t8445 = a0_t8446;
if (!a0_t8445) {
a0_s2140* a0_t8450 = a0_v8478;
uint64_t a0_t8452 = (uint64_t)(0ULL);
a0_s2140* a0_t8451 = (a0_s2140*)(uintptr_t)a0_t8452;
bool a0_t8449 = a0_t8450==a0_t8451;
a0_t8445 = a0_t8449;
}
if (a0_t8445) {
return;
}
uint64_t a0_t8457 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t8458 = (uint64_t)_Alignof(uint64_t);
bool a0_t8456 = a0_t8457>a0_t8458;
if (a0_t8456) {
a0_s2140* a0_t8470 = a0_v8478;
uint64_t a0_t8469 = (uint64_t)(uintptr_t)a0_t8470;
uint64_t a0_t8472 = (uint64_t)sizeof(void*);
uint64_t a0_t8471 = (uint64_t)a0_t8472;
uint64_t a0_t8468 = (uint64_t)((uint64_t)a0_t8469-(uint64_t)a0_t8471);
void** a0_t8467 = (void**)(uintptr_t)a0_t8468;
void** a0_v8466 = a0_t8467;
void** a0_t8477 = a0_v8466;
void *a0_p8476 = a0_t8477;
void* a0_t8476;
__builtin_memcpy(&a0_t8476,a0_p8476,sizeof(a0_t8476));
free(a0_t8476);
a0_unit a0_t8474 = {};
}
else {
{
a0_s2140* a0_t8464 = a0_v8478;
void* a0_t8463 = (void*)a0_t8464;
free(a0_t8463);
a0_unit a0_t8461 = {};
}
}
}
static bool a0_f8479(a0_s2149* a0_v8646,uint64_t a0_v8647) {
uint64_t a0_t8483 = a0_v8647;
a0_s2149* a0_t8485 = a0_v8646;
void *a0_p8484 = (uint8_t*)a0_t8485 + 16ULL;
uint64_t a0_t8484;
__builtin_memcpy(&a0_t8484,a0_p8484,sizeof(a0_t8484));
bool a0_t8482 = a0_t8483<=a0_t8484;
if (a0_t8482) {
bool a0_t8488 = true;
return a0_t8488;
}
uint64_t a0_t8491 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t8490 = (uint64_t)a0_t8491;
uint64_t a0_v8489 = a0_t8490;
uint64_t a0_t8494 = a0_v8489;
uint64_t a0_t8495 = (uint64_t)(0ULL);
bool a0_t8493 = a0_t8494==a0_t8495;
if (a0_t8493) {
a0_s2149* a0_t8499 = a0_v8646;
void *a0_p8498 = (uint8_t*)a0_t8499 + 0ULL;
uint64_t a0_t8501 = (uint64_t)_Alignof(a0_s2140);
a0_s2140* a0_t8500 = (a0_s2140*)(uintptr_t)a0_t8501;
__builtin_memcpy(a0_p8498,&a0_t8500,sizeof(a0_t8500));
a0_s2149* a0_t8504 = a0_v8646;
void *a0_p8503 = (uint8_t*)a0_t8504 + 16ULL;
uint64_t a0_t8505 = a0_v8647;
__builtin_memcpy(a0_p8503,&a0_t8505,sizeof(a0_t8505));
bool a0_t8507 = true;
return a0_t8507;
}
uint64_t a0_t8510 = a0_v8647;
uint64_t a0_t8514 = (uint64_t)sizeof(a0_s2140);
uint64_t a0_t8513 = (uint64_t)a0_t8514;
uint64_t a0_t8516 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t8515 = (uint64_t)a0_t8516;
uint64_t a0_t8511 = a0_f147(a0_t8513,a0_t8515);
bool a0_t8509 = a0_t8510>a0_t8511;
if (a0_t8509) {
bool a0_t8519 = false;
return a0_t8519;
}
uint64_t a0_t8522 = (uint64_t)_Alignof(a0_s2140);
uint64_t a0_t8521 = (uint64_t)a0_t8522;
uint64_t a0_v8520 = a0_t8521;
uint64_t a0_t8525 = a0_v8520;
uint64_t a0_t8527 = (uint64_t)_Alignof(uint64_t);
uint64_t a0_t8526 = (uint64_t)a0_t8527;
bool a0_t8524 = a0_t8525>a0_t8526;
if (a0_t8524) {
uint64_t a0_t8531 = (uint64_t)sizeof(void*);
uint64_t a0_t8530 = (uint64_t)a0_t8531;
uint64_t a0_v8529 = a0_t8530;
uint64_t a0_t8535 = a0_v8529;
uint64_t a0_t8536 = a0_v8520;
uint64_t a0_t8534 = (uint64_t)((uint64_t)a0_t8535+(uint64_t)a0_t8536);
uint64_t a0_t8537 = (uint64_t)(1ULL);
uint64_t a0_t8533 = (uint64_t)((uint64_t)a0_t8534-(uint64_t)a0_t8537);
uint64_t a0_v8532 = a0_t8533;
uint64_t a0_t8544 = a0_v8647;
uint64_t a0_t8545 = a0_v8489;
uint64_t a0_t8543 = (uint64_t)((uint64_t)a0_t8544*(uint64_t)a0_t8545);
uint64_t a0_t8546 = a0_v8532;
uint64_t a0_t8542 = (uint64_t)((uint64_t)a0_t8543+(uint64_t)a0_t8546);
uint64_t a0_t8541 = (uint64_t)a0_t8542;
void* a0_t8539 = malloc(a0_t8541);
void* a0_v8538 = a0_t8539;
void* a0_t8549 = a0_v8538;
uint64_t a0_t8551 = (uint64_t)(0ULL);
void* a0_t8550 = (void*)(uintptr_t)a0_t8551;
bool a0_t8548 = a0_t8549==a0_t8550;
if (a0_t8548) {
bool a0_t8554 = false;
return a0_t8554;
}
void* a0_t8558 = a0_v8538;
uint64_t a0_t8557 = (uint64_t)(uintptr_t)a0_t8558;
uint64_t a0_t8559 = a0_v8529;
uint64_t a0_t8556 = (uint64_t)((uint64_t)a0_t8557+(uint64_t)a0_t8559);
uint64_t a0_v8555 = a0_t8556;
uint64_t a0_t8563 = a0_v8520;
uint64_t a0_t8565 = a0_v8555;
uint64_t a0_t8566 = a0_v8520;
uint64_t a0_t8564 = (uint64_t)a0_udiv(a0_t8565,a0_t8566,64,1);
uint64_t a0_t8562 = (uint64_t)((uint64_t)a0_t8563-(uint64_t)a0_t8564);
uint64_t a0_t8567 = a0_v8520;
uint64_t a0_t8561 = (uint64_t)a0_udiv(a0_t8562,a0_t8567,64,1);
uint64_t a0_v8560 = a0_t8561;
uint64_t a0_t8571 = a0_v8555;
uint64_t a0_t8572 = a0_v8560;
uint64_t a0_t8570 = (uint64_t)((uint64_t)a0_t8571+(uint64_t)a0_t8572);
a0_s2140* a0_t8569 = (a0_s2140*)(uintptr_t)a0_t8570;
a0_s2140* a0_v8568 = a0_t8569;
a0_s2140* a0_t8577 = a0_v8568;
uint64_t a0_t8576 = (uint64_t)(uintptr_t)a0_t8577;
uint64_t a0_t8578 = a0_v8529;
uint64_t a0_t8575 = (uint64_t)((uint64_t)a0_t8576-(uint64_t)a0_t8578);
void** a0_t8574 = (void**)(uintptr_t)a0_t8575;
void** a0_v8573 = a0_t8574;
void** a0_t8581 = a0_v8573;
void *a0_p8580 = a0_t8581;
void* a0_t8582 = a0_v8538;
__builtin_memcpy(a0_p8580,&a0_t8582,sizeof(a0_t8582));
a0_s2149* a0_t8586 = a0_v8646;
void *a0_p8585 = (uint8_t*)a0_t8586 + 8ULL;
uint64_t a0_t8585;
__builtin_memcpy(&a0_t8585,a0_p8585,sizeof(a0_t8585));
uint64_t a0_t8587 = (uint64_t)(0ULL);
bool a0_t8584 = a0_t8585!=a0_t8587;
if (a0_t8584) {
a0_s2140* a0_t8593 = a0_v8568;
void* a0_t8592 = (void*)a0_t8593;
a0_s2149* a0_t8596 = a0_v8646;
void *a0_p8595 = (uint8_t*)a0_t8596 + 0ULL;
a0_s2140* a0_t8595;
__builtin_memcpy(&a0_t8595,a0_p8595,sizeof(a0_t8595));
void* a0_t8594 = (void*)a0_t8595;
a0_s2149* a0_t8600 = a0_v8646;
void *a0_p8599 = (uint8_t*)a0_t8600 + 8ULL;
uint64_t a0_t8599;
__builtin_memcpy(&a0_t8599,a0_p8599,sizeof(a0_t8599));
uint64_t a0_t8601 = a0_v8489;
uint64_t a0_t8598 = (uint64_t)((uint64_t)a0_t8599*(uint64_t)a0_t8601);
uint64_t a0_t8597 = (uint64_t)a0_t8598;
void* a0_t8590 = memcpy(a0_t8592,a0_t8594,a0_t8597);
}
a0_s2149* a0_t8606 = a0_v8646;
void *a0_p8605 = (uint8_t*)a0_t8606 + 0ULL;
a0_s2140* a0_t8605;
__builtin_memcpy(&a0_t8605,a0_p8605,sizeof(a0_t8605));
a0_f8442(a0_t8605);
a0_unit a0_t8603 = {};
a0_s2149* a0_t8609 = a0_v8646;
void *a0_p8608 = (uint8_t*)a0_t8609 + 0ULL;
a0_s2140* a0_t8610 = a0_v8568;
__builtin_memcpy(a0_p8608,&a0_t8610,sizeof(a0_t8610));
a0_s2149* a0_t8613 = a0_v8646;
void *a0_p8612 = (uint8_t*)a0_t8613 + 16ULL;
uint64_t a0_t8614 = a0_v8647;
__builtin_memcpy(a0_p8612,&a0_t8614,sizeof(a0_t8614));
bool a0_t8616 = true;
return a0_t8616;
}
a0_s2149* a0_t8623 = a0_v8646;
void *a0_p8622 = (uint8_t*)a0_t8623 + 0ULL;
a0_s2140* a0_t8622;
__builtin_memcpy(&a0_t8622,a0_p8622,sizeof(a0_t8622));
void* a0_t8621 = (void*)a0_t8622;
uint64_t a0_t8626 = a0_v8647;
uint64_t a0_t8627 = a0_v8489;
uint64_t a0_t8625 = (uint64_t)((uint64_t)a0_t8626*(uint64_t)a0_t8627);
uint64_t a0_t8624 = (uint64_t)a0_t8625;
void* a0_t8619 = realloc(a0_t8621,a0_t8624);
a0_s2140* a0_t8618 = (a0_s2140*)a0_t8619;
a0_s2140* a0_v8617 = a0_t8618;
a0_s2140* a0_t8630 = a0_v8617;
uint64_t a0_t8632 = (uint64_t)(0ULL);
a0_s2140* a0_t8631 = (a0_s2140*)(uintptr_t)a0_t8632;
bool a0_t8629 = a0_t8630==a0_t8631;
if (a0_t8629) {
bool a0_t8635 = false;
return a0_t8635;
}
a0_s2149* a0_t8638 = a0_v8646;
void *a0_p8637 = (uint8_t*)a0_t8638 + 0ULL;
a0_s2140* a0_t8639 = a0_v8617;
__builtin_memcpy(a0_p8637,&a0_t8639,sizeof(a0_t8639));
a0_s2149* a0_t8642 = a0_v8646;
void *a0_p8641 = (uint8_t*)a0_t8642 + 16ULL;
uint64_t a0_t8643 = a0_v8647;
__builtin_memcpy(a0_p8641,&a0_t8643,sizeof(a0_t8643));
bool a0_t8645 = true;
return a0_t8645;
}
static void a0_f8648(a0_s1788* a0_v8684) {
uint64_t a0_t8653 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8654 = (uint64_t)(0ULL);
bool a0_t8652 = a0_t8653==a0_t8654;
bool a0_t8651 = a0_t8652;
if (!a0_t8651) {
a0_s1788* a0_t8656 = a0_v8684;
uint64_t a0_t8658 = (uint64_t)(0ULL);
a0_s1788* a0_t8657 = (a0_s1788*)(uintptr_t)a0_t8658;
bool a0_t8655 = a0_t8656==a0_t8657;
a0_t8651 = a0_t8655;
}
if (a0_t8651) {
return;
}
uint64_t a0_t8663 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8664 = (uint64_t)_Alignof(uint64_t);
bool a0_t8662 = a0_t8663>a0_t8664;
if (a0_t8662) {
a0_s1788* a0_t8676 = a0_v8684;
uint64_t a0_t8675 = (uint64_t)(uintptr_t)a0_t8676;
uint64_t a0_t8678 = (uint64_t)sizeof(void*);
uint64_t a0_t8677 = (uint64_t)a0_t8678;
uint64_t a0_t8674 = (uint64_t)((uint64_t)a0_t8675-(uint64_t)a0_t8677);
void** a0_t8673 = (void**)(uintptr_t)a0_t8674;
void** a0_v8672 = a0_t8673;
void** a0_t8683 = a0_v8672;
void *a0_p8682 = a0_t8683;
void* a0_t8682;
__builtin_memcpy(&a0_t8682,a0_p8682,sizeof(a0_t8682));
free(a0_t8682);
a0_unit a0_t8680 = {};
}
else {
{
a0_s1788* a0_t8670 = a0_v8684;
void* a0_t8669 = (void*)a0_t8670;
free(a0_t8669);
a0_unit a0_t8667 = {};
}
}
}
static bool a0_f8685(a0_s1797* a0_v8852,uint64_t a0_v8853) {
uint64_t a0_t8689 = a0_v8853;
a0_s1797* a0_t8691 = a0_v8852;
void *a0_p8690 = (uint8_t*)a0_t8691 + 16ULL;
uint64_t a0_t8690;
__builtin_memcpy(&a0_t8690,a0_p8690,sizeof(a0_t8690));
bool a0_t8688 = a0_t8689<=a0_t8690;
if (a0_t8688) {
bool a0_t8694 = true;
return a0_t8694;
}
uint64_t a0_t8697 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8696 = (uint64_t)a0_t8697;
uint64_t a0_v8695 = a0_t8696;
uint64_t a0_t8700 = a0_v8695;
uint64_t a0_t8701 = (uint64_t)(0ULL);
bool a0_t8699 = a0_t8700==a0_t8701;
if (a0_t8699) {
a0_s1797* a0_t8705 = a0_v8852;
void *a0_p8704 = (uint8_t*)a0_t8705 + 0ULL;
uint64_t a0_t8707 = (uint64_t)_Alignof(a0_s1788);
a0_s1788* a0_t8706 = (a0_s1788*)(uintptr_t)a0_t8707;
__builtin_memcpy(a0_p8704,&a0_t8706,sizeof(a0_t8706));
a0_s1797* a0_t8710 = a0_v8852;
void *a0_p8709 = (uint8_t*)a0_t8710 + 16ULL;
uint64_t a0_t8711 = a0_v8853;
__builtin_memcpy(a0_p8709,&a0_t8711,sizeof(a0_t8711));
bool a0_t8713 = true;
return a0_t8713;
}
uint64_t a0_t8716 = a0_v8853;
uint64_t a0_t8720 = (uint64_t)sizeof(a0_s1788);
uint64_t a0_t8719 = (uint64_t)a0_t8720;
uint64_t a0_t8722 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8721 = (uint64_t)a0_t8722;
uint64_t a0_t8717 = a0_f147(a0_t8719,a0_t8721);
bool a0_t8715 = a0_t8716>a0_t8717;
if (a0_t8715) {
bool a0_t8725 = false;
return a0_t8725;
}
uint64_t a0_t8728 = (uint64_t)_Alignof(a0_s1788);
uint64_t a0_t8727 = (uint64_t)a0_t8728;
uint64_t a0_v8726 = a0_t8727;
uint64_t a0_t8731 = a0_v8726;
uint64_t a0_t8733 = (uint64_t)_Alignof(uint64_t);
uint64_t a0_t8732 = (uint64_t)a0_t8733;
bool a0_t8730 = a0_t8731>a0_t8732;
if (a0_t8730) {
uint64_t a0_t8737 = (uint64_t)sizeof(void*);
uint64_t a0_t8736 = (uint64_t)a0_t8737;
uint64_t a0_v8735 = a0_t8736;
uint64_t a0_t8741 = a0_v8735;
uint64_t a0_t8742 = a0_v8726;
uint64_t a0_t8740 = (uint64_t)((uint64_t)a0_t8741+(uint64_t)a0_t8742);
uint64_t a0_t8743 = (uint64_t)(1ULL);
uint64_t a0_t8739 = (uint64_t)((uint64_t)a0_t8740-(uint64_t)a0_t8743);
uint64_t a0_v8738 = a0_t8739;
uint64_t a0_t8750 = a0_v8853;
uint64_t a0_t8751 = a0_v8695;
uint64_t a0_t8749 = (uint64_t)((uint64_t)a0_t8750*(uint64_t)a0_t8751);
uint64_t a0_t8752 = a0_v8738;
uint64_t a0_t8748 = (uint64_t)((uint64_t)a0_t8749+(uint64_t)a0_t8752);
uint64_t a0_t8747 = (uint64_t)a0_t8748;
void* a0_t8745 = malloc(a0_t8747);
void* a0_v8744 = a0_t8745;
void* a0_t8755 = a0_v8744;
uint64_t a0_t8757 = (uint64_t)(0ULL);
void* a0_t8756 = (void*)(uintptr_t)a0_t8757;
bool a0_t8754 = a0_t8755==a0_t8756;
if (a0_t8754) {
bool a0_t8760 = false;
return a0_t8760;
}
void* a0_t8764 = a0_v8744;
uint64_t a0_t8763 = (uint64_t)(uintptr_t)a0_t8764;
uint64_t a0_t8765 = a0_v8735;
uint64_t a0_t8762 = (uint64_t)((uint64_t)a0_t8763+(uint64_t)a0_t8765);
uint64_t a0_v8761 = a0_t8762;
uint64_t a0_t8769 = a0_v8726;
uint64_t a0_t8771 = a0_v8761;
uint64_t a0_t8772 = a0_v8726;
uint64_t a0_t8770 = (uint64_t)a0_udiv(a0_t8771,a0_t8772,64,1);
uint64_t a0_t8768 = (uint64_t)((uint64_t)a0_t8769-(uint64_t)a0_t8770);
uint64_t a0_t8773 = a0_v8726;
uint64_t a0_t8767 = (uint64_t)a0_udiv(a0_t8768,a0_t8773,64,1);
uint64_t a0_v8766 = a0_t8767;
uint64_t a0_t8777 = a0_v8761;
uint64_t a0_t8778 = a0_v8766;
uint64_t a0_t8776 = (uint64_t)((uint64_t)a0_t8777+(uint64_t)a0_t8778);
a0_s1788* a0_t8775 = (a0_s1788*)(uintptr_t)a0_t8776;
a0_s1788* a0_v8774 = a0_t8775;
a0_s1788* a0_t8783 = a0_v8774;
uint64_t a0_t8782 = (uint64_t)(uintptr_t)a0_t8783;
uint64_t a0_t8784 = a0_v8735;
uint64_t a0_t8781 = (uint64_t)((uint64_t)a0_t8782-(uint64_t)a0_t8784);
void** a0_t8780 = (void**)(uintptr_t)a0_t8781;
void** a0_v8779 = a0_t8780;
void** a0_t8787 = a0_v8779;
void *a0_p8786 = a0_t8787;
void* a0_t8788 = a0_v8744;
__builtin_memcpy(a0_p8786,&a0_t8788,sizeof(a0_t8788));
a0_s1797* a0_t8792 = a0_v8852;
void *a0_p8791 = (uint8_t*)a0_t8792 + 8ULL;
uint64_t a0_t8791;
__builtin_memcpy(&a0_t8791,a0_p8791,sizeof(a0_t8791));
uint64_t a0_t8793 = (uint64_t)(0ULL);
bool a0_t8790 = a0_t8791!=a0_t8793;
if (a0_t8790) {
a0_s1788* a0_t8799 = a0_v8774;
void* a0_t8798 = (void*)a0_t8799;
a0_s1797* a0_t8802 = a0_v8852;
void *a0_p8801 = (uint8_t*)a0_t8802 + 0ULL;
a0_s1788* a0_t8801;
__builtin_memcpy(&a0_t8801,a0_p8801,sizeof(a0_t8801));
void* a0_t8800 = (void*)a0_t8801;
a0_s1797* a0_t8806 = a0_v8852;
void *a0_p8805 = (uint8_t*)a0_t8806 + 8ULL;
uint64_t a0_t8805;
__builtin_memcpy(&a0_t8805,a0_p8805,sizeof(a0_t8805));
uint64_t a0_t8807 = a0_v8695;
uint64_t a0_t8804 = (uint64_t)((uint64_t)a0_t8805*(uint64_t)a0_t8807);
uint64_t a0_t8803 = (uint64_t)a0_t8804;
void* a0_t8796 = memcpy(a0_t8798,a0_t8800,a0_t8803);
}
a0_s1797* a0_t8812 = a0_v8852;
void *a0_p8811 = (uint8_t*)a0_t8812 + 0ULL;
a0_s1788* a0_t8811;
__builtin_memcpy(&a0_t8811,a0_p8811,sizeof(a0_t8811));
a0_f8648(a0_t8811);
a0_unit a0_t8809 = {};
a0_s1797* a0_t8815 = a0_v8852;
void *a0_p8814 = (uint8_t*)a0_t8815 + 0ULL;
a0_s1788* a0_t8816 = a0_v8774;
__builtin_memcpy(a0_p8814,&a0_t8816,sizeof(a0_t8816));
a0_s1797* a0_t8819 = a0_v8852;
void *a0_p8818 = (uint8_t*)a0_t8819 + 16ULL;
uint64_t a0_t8820 = a0_v8853;
__builtin_memcpy(a0_p8818,&a0_t8820,sizeof(a0_t8820));
bool a0_t8822 = true;
return a0_t8822;
}
a0_s1797* a0_t8829 = a0_v8852;
void *a0_p8828 = (uint8_t*)a0_t8829 + 0ULL;
a0_s1788* a0_t8828;
__builtin_memcpy(&a0_t8828,a0_p8828,sizeof(a0_t8828));
void* a0_t8827 = (void*)a0_t8828;
uint64_t a0_t8832 = a0_v8853;
uint64_t a0_t8833 = a0_v8695;
uint64_t a0_t8831 = (uint64_t)((uint64_t)a0_t8832*(uint64_t)a0_t8833);
uint64_t a0_t8830 = (uint64_t)a0_t8831;
void* a0_t8825 = realloc(a0_t8827,a0_t8830);
a0_s1788* a0_t8824 = (a0_s1788*)a0_t8825;
a0_s1788* a0_v8823 = a0_t8824;
a0_s1788* a0_t8836 = a0_v8823;
uint64_t a0_t8838 = (uint64_t)(0ULL);
a0_s1788* a0_t8837 = (a0_s1788*)(uintptr_t)a0_t8838;
bool a0_t8835 = a0_t8836==a0_t8837;
if (a0_t8835) {
bool a0_t8841 = false;
return a0_t8841;
}
a0_s1797* a0_t8844 = a0_v8852;
void *a0_p8843 = (uint8_t*)a0_t8844 + 0ULL;
a0_s1788* a0_t8845 = a0_v8823;
__builtin_memcpy(a0_p8843,&a0_t8845,sizeof(a0_t8845));
a0_s1797* a0_t8848 = a0_v8852;
void *a0_p8847 = (uint8_t*)a0_t8848 + 16ULL;
uint64_t a0_t8849 = a0_v8853;
__builtin_memcpy(a0_p8847,&a0_t8849,sizeof(a0_t8849));
bool a0_t8851 = true;
return a0_t8851;
}
