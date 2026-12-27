//go:build windows && (amd64 || arm64)

package main

import (
	"fmt"
	"syscall"
	"time"
	"unsafe"
)

const hlsl = `
Texture2D<float4> source : register(t0);

float4 vs(uint id : SV_VertexID) : SV_Position {
    // Clockwise in the 64x64 viewport, with the default rasterizer.
    float2 p = id == 0 ? float2(-0.75, 0.75) :
               id == 1 ? float2( 0.75, 0.75) : float2(-0.75, 0.0);
    return float4(p, 0.5, 1.0);
}

float4 ps(float4 pos : SV_Position) : SV_Target {
    return source.Load(int3(int2(pos.xy), 0)).bgra;
}
`

func shader(dev *object, compile *syscall.Proc, entry string, slot int) (*object, error) {
	src := []byte(hlsl)
	name, profile := []byte(entry+"\x00"), []byte(entry+"_5_0\x00")
	var code *object
	hr, _, _ := compile.Call(uintptr(unsafe.Pointer(&src[0])), uintptr(len(src)), 0, 0, 0,
		uintptr(unsafe.Pointer(&name[0])), uintptr(unsafe.Pointer(&profile[0])), 0, 0,
		uintptr(unsafe.Pointer(&code)), 0)
	if err := code.valid("D3DCompile "+entry+"_5_0", hr); err != nil {
		return nil, err
	}
	defer code.release()
	var out *object
	hr = dev.call(slot, code.call(3), code.call(4), 0, uintptr(unsafe.Pointer(&out)))
	return out, out.valid("create shader "+entry, hr)
}

const (
	shaderResource = 0x08
	renderTarget   = 0x20
	cpuRead        = 0x20000
)

func texture(dev *object, bind uint32) (*object, error) {
	const rgba8UNorm, staging = 28, 3
	desc := struct { // D3D11_TEXTURE2D_DESC
		Width, Height, Mips, ArraySize, Format   uint32
		Samples, Quality, Usage, Bind, CPU, Misc uint32
	}{Width: side, Height: side, Mips: 1, ArraySize: 1, Format: rgba8UNorm, Samples: 1, Bind: bind}
	if bind == 0 {
		desc.Usage, desc.CPU = staging, cpuRead
	}
	var out *object
	hr := dev.call(5, uintptr(unsafe.Pointer(&desc)), 0, uintptr(unsafe.Pointer(&out)))
	return out, out.valid(fmt.Sprintf("CreateTexture2D bind=%#x", bind), hr)
}

func view(dev, tex *object, slot int, op string) (*object, error) {
	var out *object
	hr := dev.call(slot, tex.ptr(), 0, uintptr(unsafe.Pointer(&out)))
	return out, out.valid(op, hr)
}

type mappedResource struct {
	Data                 unsafe.Pointer
	RowPitch, DepthPitch uint32
}

func (mapped *mappedResource) readback(ctx, staging, src *object, dst *frame) error {
	ctx.call(47, staging.ptr(), src.ptr()) // CopyResource
	const mapRead = 1
	hr := ctx.call(14, staging.ptr(), 0, mapRead, 0, uintptr(unsafe.Pointer(mapped)))
	if err := status("Map(READ)", hr); err != nil {
		return err
	}
	defer func() {
		ctx.call(15, staging.ptr(), 0) // Unmap
		*mapped = mappedResource{}
	}()
	pitch := int(mapped.RowPitch)
	if mapped.Data == nil || pitch < stride {
		return fmt.Errorf("invalid mapped resource (pitch=%d)", pitch)
	}
	data := unsafe.Slice((*byte)(mapped.Data), pitch*(side-1)+stride)
	return dst.readRows(data, pitch)
}

func exercise(dev, ctx *object, frames int) error {
	compile, err := systemProc("d3dcompiler_47.dll", "D3DCompile")
	if err != nil {
		return err
	}
	vs, err := shader(dev, compile, "vs", 12)
	if err != nil {
		return err
	}
	defer vs.release()
	ps, err := shader(dev, compile, "ps", 15)
	if err != nil {
		return err
	}
	defer ps.release()
	input, err := texture(dev, shaderResource)
	if err != nil {
		return err
	}
	defer input.release()
	target, err := texture(dev, renderTarget)
	if err != nil {
		return err
	}
	defer target.release()
	staging, err := texture(dev, 0)
	if err != nil {
		return err
	}
	defer staging.release()
	srv, err := view(dev, input, 7, "CreateShaderResourceView")
	if err != nil {
		return err
	}
	defer srv.release()
	rtv, err := view(dev, target, 9, "CreateRenderTargetView")
	if err != nil {
		return err
	}
	defer rtv.release()

	viewport := [6]float32{0, 0, side, side, 0, 1}
	ctx.call(44, 1, uintptr(unsafe.Pointer(&viewport))) // RSSetViewports
	ctx.call(24, 4)                                     // IASetPrimitiveTopology(TRIANGLELIST)
	ctx.call(11, vs.ptr(), 0, 0)                        // VSSetShader
	ctx.call(9, ps.ptr(), 0, 0)                         // PSSetShader
	defer ctx.call(110)                                 // ClearState

	var upload, pixels frame
	var copies, draws times
	var mapped mappedResource
	var clear [4]float32
	var unbound *object
	update := func() {
		ctx.call(48, input.ptr(), 0, 0, uintptr(unsafe.Pointer(&upload[0])), stride, 0) // UpdateSubresource
	}
	setClear := func(i int) {
		for j, b := range background(i) {
			clear[j] = float32(b) / 255
		}
	}
	draw := func() error {
		ctx.call(50, rtv.ptr(), uintptr(unsafe.Pointer(&clear))) // ClearRenderTargetView
		ctx.call(33, 1, uintptr(unsafe.Pointer(&rtv)), 0)        // OMSetRenderTargets
		ctx.call(8, 0, 1, uintptr(unsafe.Pointer(&srv)))         // PSSetShaderResources
		ctx.call(13, 3, 0)                                       // Draw
		ctx.call(8, 0, 1, uintptr(unsafe.Pointer(&unbound)))
		ctx.call(33, 0, 0, 0)
		return mapped.readback(ctx, staging, target, &pixels)
	}
	for i := range warmups + samples {
		upload.fill(i)
		start := time.Now()
		update()
		if err := mapped.readback(ctx, staging, input, &pixels); err != nil {
			return fmt.Errorf("texture copy iteration=%d: %w", i, err)
		}
		elapsed := time.Since(start)
		if err := pixels.check(i, false); err != nil {
			return fmt.Errorf("texture copy: %w", err)
		}
		if i >= warmups {
			copies[i-warmups] = elapsed
		}

		setClear(i)
		start = time.Now()
		if err := draw(); err != nil {
			return fmt.Errorf("triangle iteration=%d: %w", i, err)
		}
		elapsed = time.Since(start)
		if err := pixels.check(i, true); err != nil {
			return fmt.Errorf("triangle: %w", err)
		}
		if i >= warmups {
			draws[i-warmups] = elapsed
		}
	}
	fmt.Printf("size=%dx%d format=RGBA8_UNORM warmups=%d samples=%d verified_pixels_per_readback=%d\n",
		side, side, warmups, samples, side*side)
	report("upload_copy_readback", copies)
	report("clear_bind_draw_unbind_copy_readback", draws)
	if frames == 0 {
		return nil
	}

	fmt.Printf("continuous frames_requested=%d scope=generate_upload_draw_readback_validate serialized=true\n", frames)
	stats, err := measureFrames(frames, func(i int) error {
		upload.fill(i)
		update()
		setClear(i)
		if err := draw(); err != nil {
			return fmt.Errorf("triangle iteration=%d: %w", i, err)
		}
		return pixels.check(i, true)
	})
	if err != nil {
		return err
	}
	fmt.Printf("cpu_wall_ns scope=continuous_offscreen_frame verified_frames=%d mean=%d p50=%d p95=%d p99=%d max=%d slowest_1pct_mean=%d slowest_0.1pct_mean=%d\n",
		frames, stats.mean, stats.p50, stats.p95, stats.p99, stats.worst, stats.slowest1, stats.slowest01)
	return nil
}

func report(scope string, measurements times) {
	a, b, c := measurements.percentiles()
	fmt.Printf("cpu_wall_ns scope=%s p50=%d p95=%d p99=%d\n", scope, a, b, c)
}
