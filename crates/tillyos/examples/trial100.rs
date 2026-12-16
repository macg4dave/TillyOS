use tillyos::{fdt::Fdt,magneton_dtb::{TurboCluster,export_turbo}};
fn cells(v:&[u32])->Vec<u8>{v.iter().flat_map(|n|n.to_be_bytes()).collect()}
fn main()->tillyos::Result<()> {
 let path=std::path::Path::new("target/little-fh2-base.dtb");
 export_turbo("target/stock100.dtb".as_ref(),path,TurboCluster::A55)?;
 let mut tree=Fdt::parse(&std::fs::read(path).unwrap())?;
 let ap=tree.require("/soc/syscon@1000c000")?;
 assert!(ap.prop_strings("compatible").contains(&"mediatek,mt8186-apmixedsys"));
 let mut clocks=ap.prop("phandle").unwrap().to_vec();
 assert_eq!(clocks.len(),4);
 clocks.extend(cells(&[0]));
 let fh=tree.node_mut("/fhctl@1000ce00").unwrap();
 assert_eq!(fh.prop_str("status"),Some("disabled"));
 assert_eq!(fh.prop_str("compatible"),Some("mediatek,mt8186-fhctl"));
 assert_eq!(fh.prop("reg").unwrap(),cells(&[0,0x1000ce00,0,0x200]));
 let mut both=fh.prop("clocks").unwrap().to_vec();
 assert_eq!(both,cells(&[2,11]));
 both.extend(clocks);
 fh.set_prop("clocks",both);
 fh.set_prop("mediatek,hopping-ssc-percent",cells(&[0,0]));
 fh.set_prop("status",b"okay\0".to_vec());
 let bytes=tree.to_bytes()?;
 assert_eq!(tree,Fdt::parse(&bytes)?);
 std::fs::write("target/fh13b.dtb",bytes).unwrap();
 Ok(())
}
