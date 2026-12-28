declare module "*?responsive" {
  const image: {
    sources: { type: string; srcset: string; sizes: string }[];
    sizes: string;
    srcset: string;
    src: string;
    discarded: string[];
    width: number;
    height: number;
  };
  export default image;
}
