use super::*;
use crate::mesh_emu;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).filter(|v| *v > 0).unwrap_or(default)
}

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;

fn bytecode(bytes: &[u8]) -> D3D12_SHADER_BYTECODE {
    D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() }
}

fn check_debug(host: &Host, frame: u64, where_: &str) {
    if let Some(msgs) = host.log_messages() {
        if !msgs.is_empty() {
            panic!("D3D12 debug messages frame {frame} {where_}:\n{msgs}");
        }
    }
    if let Err(e) = unsafe { host.device.GetDeviceRemovedReason() } {
        panic!("device removed frame {frame} {where_}: {e:?}\n{}", host.log_messages().unwrap_or_default());
    }
}

struct Geo {
    cs_root: ID3D12RootSignature,
    cs_pso: ID3D12PipelineState,
    gfx_root: ID3D12RootSignature,
    gfx_pso: ID3D12PipelineState,
    emu: larp_shader::emit::MeshEmu,
}

impl Geo {
    fn new(host: &Host) -> Self {
        let emu = larp_shader::emit::MeshEmu {
            threads: 128,
            max_vertices: 64,
            max_primitives: 64,
            vertex_dwords: 4,
            prim_dwords: 0,
            reads_group_id: false,
            vertex_outputs: vec![larp_shader::emit::MeshOutput {
                name: "SV_Position".into(),
                index: 0,
                kind: 3,
                comp: 9,
                interp: 4,
                row: Some(0),
                col: 0,
                cols: 4,
                dword_offset: 0,
            }],
            prim_outputs: vec![],
        };
        let group_bytes = emu.group_bytes();
        let space = larp_shader::emit::MESH_EMU_SPACE;
        let cs_src = format!(
            "RWByteAddressBuffer mesh_out : register(u0, space{space});\n\
             [numthreads(1, 1, 1)]\n\
             void main(uint3 gid : SV_GroupID) {{\n\
               uint base = gid.x * {group_bytes}u;\n\
               for (uint p = 0u; p < 64u; ++p) mesh_out.Store(base + p * 4u, 0x80000000u);\n\
               mesh_out.Store(base + 0u, (0u) | (1u << 10u) | (2u << 20u));\n\
               uint vbase = base + 256u;\n\
               mesh_out.Store4(vbase + 0u,  asuint(float4(-1.0, -1.0, 0.25, 1.0)));\n\
               mesh_out.Store4(vbase + 16u, asuint(float4( 3.0, -1.0, 0.25, 1.0)));\n\
               mesh_out.Store4(vbase + 32u, asuint(float4(-1.0,  3.0, 0.25, 1.0)));\n\
             }}"
        );
        let ps_src = "ByteAddressBuffer material : register(t0);\n\
             cbuffer Layer : register(b0) { uint failed_depth; }\n\
             float4 main(float4 position : SV_Position) : SV_Target {\n\
               if (failed_depth != 0 || position.z >= 0.5) return float4(1, 0, 1, 1);\n\
               return float4(asfloat(material.Load3(0)), 1);\n\
             }";
        let unpack_vs = larp_shader::emit::unpack_vertex_shader(&emu, None).expect("unpack_vs");
        let cs_dxil = compile_dxc(&cs_src, "cs_6_6");
        let ps_dxil = compile_dxc(ps_src, "ps_6_6");

        unsafe {
            let cs_params = [D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: space },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            }];
            let cs_root = root_signature_from_params(&host.device, &cs_params).expect("cs root");
            let cs_desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(cs_root.clone())),
                CS: bytecode(&cs_dxil),
                ..Default::default()
            };
            let cs_pso = host.device.CreateComputePipelineState(&cs_desc).expect("cs pso");
            let _ = std::mem::ManuallyDrop::into_inner(cs_desc.pRootSignature);

            let gfx_params = [
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: space },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_VERTEX,
                },
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: 0 },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                },
                D3D12_ROOT_PARAMETER {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                    Anonymous: D3D12_ROOT_PARAMETER_0 {
                        Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 1 },
                    },
                    ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                },
            ];
            let gfx_root = root_signature_from_params(&host.device, &gfx_params).expect("gfx root");
            let mut blend = D3D12_BLEND_DESC::default();
            blend.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            let mut formats = [DXGI_FORMAT_UNKNOWN; 8];
            formats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
            let gs_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::ManuallyDrop::new(Some(gfx_root.clone())),
                VS: bytecode(&unpack_vs),
                PS: bytecode(&ps_dxil),
                BlendState: blend,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: formats,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let gfx_pso = host.device.CreateGraphicsPipelineState(&gs_desc).expect("gfx pso");
            let _ = std::mem::ManuallyDrop::into_inner(gs_desc.pRootSignature);
            Self { cs_root, cs_pso, gfx_root, gfx_pso, emu }
        }
    }

    unsafe fn record(&self, list: &HostList, bufs: &mesh_emu::Buffers, args_va: u64, mat_va: u64) {
        let slot = bufs.next_slot();
        let l = &list.list;
        let out_before = list.mesh_emu_take_output(slot.index);
        let ind_before = list.mesh_emu_take_indirect(slot.index);
        mesh_emu::transitions(l, &[
            (&slot.output, out_before, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
            (&slot.indirect, ind_before, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
        ]);
        mesh_emu::uav_barrier_all(l);
        unsafe {
            l.SetComputeRootSignature(&bufs.prep_fast_root);
            l.SetPipelineState(&bufs.prep_fast_pso);
            let c: [u32; 4] = [64, self.emu.max_primitives, 0, 0];
            l.SetComputeRoot32BitConstants(0, 4, c.as_ptr().cast(), 0);
            l.SetComputeRootShaderResourceView(1, args_va);
            l.SetComputeRootUnorderedAccessView(2, slot.indirect_va);
            l.Dispatch(1, 1, 1);
        }
        mesh_emu::transition(l, &slot.indirect, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT);
        mesh_emu::uav_barrier_all(l);
        unsafe {
            l.SetComputeRootSignature(&self.cs_root);
            l.SetPipelineState(&self.cs_pso);
            l.SetComputeRootUnorderedAccessView(0, slot.output_va);
            l.ExecuteIndirect(&bufs.dispatch_sig, 1, &slot.indirect, mesh_emu::INDIRECT_DISPATCH_OFFSET, None, 0);
        }
        mesh_emu::transition(l, &slot.output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        unsafe {
            l.SetGraphicsRootSignature(&self.gfx_root);
            l.SetPipelineState(&self.gfx_pso);
            l.SetGraphicsRootShaderResourceView(0, slot.output_va);
            l.SetGraphicsRootShaderResourceView(1, mat_va);
            l.SetGraphicsRoot32BitConstant(2, 0, 0);
            l.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            l.ExecuteIndirect(&bufs.draw_sig, 1, &slot.indirect, mesh_emu::INDIRECT_DRAW_OFFSET, None, 0);
        }
    }
}
fn compile_dxc(hlsl: &str, target: &str) -> Vec<u8> {
    let dir = std::env::temp_dir().join(format!("larp-sync-repro-{}-{}", std::process::id(), fresh_id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let src = dir.join("repro.hlsl");
    let obj = dir.join("repro.dxil");
    std::fs::write(&src, hlsl).expect("write hlsl");
    let dxc = std::env::var_os("LARP_PC_DXC").unwrap_or_else(|| "dxc.exe".into());
    let out = std::process::Command::new(&dxc)
        .args(["-E", "main", "-T", target, "-Fo"]).arg(&obj).arg(&src)
        .output().expect("run dxc.exe");
    assert!(out.status.success(), "DXC failed: {}", String::from_utf8_lossy(&out.stderr));
    let bytes = std::fs::read(&obj).expect("read dxil");
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

fn create_rt(host: &Host) -> ID3D12Resource {
    let mut res = None;
    unsafe {
        host.device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: WIDTH as u64,
                Height: HEIGHT,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            None,
            &mut res,
        ).expect("rt");
    }
    res.unwrap()
}

#[test]
#[ignore = "RX 5700 XT mesh fallback + cross-queue repro"]
fn rdna1_mesh_fallback_repro() {
    let frames = env_usize("LARP_SYNC_REPRO_FRAMES", 120).min(2000) as u64;
    let host = host().expect("D3D12 device");
    let bufs = mesh_emu::buffers().expect("mesh_emu buffers");
    check_debug(host, 0, "init");

    let geo = Geo::new(host);
    let rt = create_rt(host);
    let rtv_heap: ID3D12DescriptorHeap = unsafe {
        host.device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default()
        }).unwrap()
    };
    let rtv = unsafe { rtv_heap.GetCPUDescriptorHandleForHeapStart() };
    unsafe { host.device.CreateRenderTargetView(&rt, None, rtv) };

    let (args, args_map) = host.shared_buffer(Pool::Bind, 64).expect("args");
    unsafe { std::ptr::copy_nonoverlapping([4u32, 1, 1].as_ptr(), args_map.cast::<u32>(), 3); }
    let material = host.uav_buffer(Pool::Bind, 256).expect("material");
    let (mat_up, mat_up_map) = host.upload_buffer(Pool::Upload, 256).expect("mat_up");
    unsafe { std::ptr::copy_nonoverlapping([0.0f32, 1.0f32, 0.0f32, 1.0f32].as_ptr(), mat_up_map.cast::<f32>(), 4); }

    let row_pitch = (WIDTH * 4).next_multiple_of(256);
    let rb_size = row_pitch * HEIGHT;
    let readback = host.read_back_buffer(Pool::ReadBack, rb_size as u64).expect("readback");
    let copy_q: ID3D12CommandQueue = unsafe {
        host.device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
        }).unwrap()
    };
    let fence: ID3D12Fence = unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap() };
    let mut fval = 0u64;
    let mut total_lit = 0usize;
    let args_va = unsafe { args.GetGPUVirtualAddress() };
    let mat_va = unsafe { material.GetGPUVirtualAddress() };

    for frame in 1..=frames {
        let la = host.new_list().expect("la");
        unsafe {
            la.list.ResourceBarrier(&[transition(&material, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST)]);
            la.list.CopyBufferRegion(&material, 0, &mat_up, 0, 16);
            la.list.ResourceBarrier(&[transition(&material, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        }
        la.close();

        let lb = host.new_list().expect("lb");
        unsafe {
            lb.list.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0], None);
            lb.list.OMSetRenderTargets(1, Some(&rtv), false, None);
            lb.list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: WIDTH as f32, Height: HEIGHT as f32, MinDepth: 0.0, MaxDepth: 1.0 }]);
            lb.list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: WIDTH as i32, bottom: HEIGHT as i32 }]);
            geo.record(&lb, bufs, args_va, mat_va);
        }
        lb.close();

        unsafe {
            let cmd: ID3D12CommandList = la.list.cast().unwrap();
            copy_q.ExecuteCommandLists(&[Some(cmd)]);
            fval += 1;
            copy_q.Signal(&fence, fval).unwrap();
            host.queues[crate::queues::GRAPHICS].Wait(&fence, fval).unwrap();
        }
        host.execute(&[&lb]);

        let lc = host.new_list().expect("lc");
        unsafe {
            lc.list.ResourceBarrier(&[transition(&rt, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            let fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R8G8B8A8_UNORM, Width: WIDTH, Height: HEIGHT, Depth: 1, RowPitch: row_pitch },
            };
            let dst = D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(&readback), Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: fp } };
            let src = D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(&rt), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
            lc.list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            lc.list.ResourceBarrier(&[transition(&rt, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
        }
        lc.close();
        host.execute(&[&lc]);

        unsafe {
            let mut ptr = std::ptr::null_mut();
            readback.Map(0, Some(&D3D12_RANGE { Begin: 0, End: rb_size as usize }), Some(&mut ptr)).unwrap();
            let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), rb_size as usize);
            let mut lit = 0usize;
            for y in 0..HEIGHT as usize {
                for x in 0..WIDTH as usize {
                    let px = &bytes[y * row_pitch as usize + x * 4..];
                    if px[1] > 100 { lit += 1; }
                    assert!((px[0] == 0 && px[1] == 0 && px[2] == 0) || (px[0] < 10 && px[1] > 200 && px[2] < 10), "frame {frame} ({x},{y})={:?}", &px[..4]);
                }
            }
            assert!(lit > 50, "frame {frame} lit={lit}");
            total_lit += lit;
            readback.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
        }
        check_debug(host, frame, "post-frame");
        la.reset();
        lb.reset();
        lc.reset();
    }
    eprintln!("mesh-repro: PASS frames={frames} total_lit={total_lit}");
}
